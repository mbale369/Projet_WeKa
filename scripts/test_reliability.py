"""Linux-only reliability proofs on fresh marked fixtures; never modify originals.

Optional --benchmark uses one deterministic <=5 MiB snapshot source, four vaults
(one warmup, three measured), and wait4 process metrics. No cache purge or install.
"""
from pathlib import Path
import argparse
import hashlib
import json
import os
import random
import signal
import shutil
import sqlite3
import statistics
import subprocess
import tempfile
import threading
import time
import uuid

ROOT=Path(__file__).resolve().parents[1]
HELPER=ROOT/"target/debug/weka-mcp-fixture"


def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument("--benchmark",action="store_true");args=parser.parse_args()
    if not hasattr(os,"wait4") or os.uname().sysname!="Linux":raise SystemExit("Linux wait4 required; no success assumed elsewhere")
    root=Path(tempfile.mkdtemp(prefix="reliability-",dir=ROOT/".weka-test-runs"))
    secret=f"{uuid.uuid4()}-{uuid.uuid4()}"
    env={"PATH":os.defpath,"HOME":str(root),"WEKA_MCP_FIXTURE_PASSWORD":secret,"WEKA_KOPIA_BINARY":str(Path.home()/".local/share/weka-tools/kopia/0.23.1/kopia-0.23.1-linux-x64/kopia")}
    records=[]
    def run(directory,*steps,timeout=110):
        started=time.monotonic();process=subprocess.Popen([str(HELPER),str(directory),*steps],cwd=ROOT,env=env,stdin=subprocess.DEVNULL,stdout=subprocess.PIPE,stderr=subprocess.PIPE,start_new_session=True)
        buffers=[bytearray(),bytearray()];overflow=[]
        def drain(stream,index):
            while chunk:=stream.read(65536):
                if len(buffers[index])+len(chunk)>1024*1024:overflow.append(True);break
                buffers[index].extend(chunk)
            stream.close()
        threads=[threading.Thread(target=drain,args=(process.stdout,0),daemon=True),threading.Thread(target=drain,args=(process.stderr,1),daemon=True)]
        for thread in threads:thread.start()
        usage=None
        while time.monotonic()-started<timeout:
            pid,status,rusage=os.wait4(process.pid,os.WNOHANG)
            if pid:
                process.returncode=os.waitstatus_to_exitcode(status);usage=rusage;break
            time.sleep(.01)
        if usage is None:
            os.killpg(process.pid,signal.SIGKILL);_,status,usage=os.wait4(process.pid,0);process.returncode=os.waitstatus_to_exitcode(status)
        for thread in threads:thread.join(timeout=2)
        if overflow or any(thread.is_alive() for thread in threads):raise RuntimeError("Fixture process output limit or unfinished output stream")
        stdout=bytes(buffers[0]).decode(errors="replace");stderr=bytes(buffers[1]).decode(errors="replace")
        if secret in stdout or secret in stderr:raise RuntimeError("Secret leak in fixture output; value withheld")
        if process.returncode!=0:raise RuntimeError(f"Reliability fixture operation failed: {steps}; exit {process.returncode}; "+stderr.replace(secret,"[REDACTED]")[:1600])
        value=json.loads(stdout.splitlines()[-1]);metric={"steps":list(steps),"process_wall_seconds":time.monotonic()-started,"cpu_user_seconds":usage.ru_utime,"cpu_system_seconds":usage.ru_stime,"wait4_max_rss_kib":usage.ru_maxrss,"kernel_input_blocks":usage.ru_inblock,"kernel_output_blocks":usage.ru_oublock}
        if "operation_seconds" in value:metric["operation_seconds"]=value["operation_seconds"]
        records.append(metric);return value,metric
    fixture=root/"faults";fixture.mkdir();run(fixture)
    manifest=json.loads((fixture/"fixture.json").read_text());run(fixture,"sync-all")
    original_catalogue=fixture/"data/catalog.sqlite"
    before_catalogue=hashlib.sha256(original_catalogue.read_bytes()).hexdigest()
    before_sources={str(p):hashlib.sha256(p.read_bytes()).hexdigest() for project in manifest["projects"] for p in Path(project["source"]).rglob("*") if p.is_file()}
    recovered,_=run(fixture,"recover")
    assert recovered["recovered"] and recovered["summary"]["schema"]==3 and recovered["summary"]["original_source_index_reconstructed"] is False
    assert recovered["restored_exactly"]==["git","snapshot","hybrid"]
    assert hashlib.sha256(original_catalogue.read_bytes()).hexdigest()==before_catalogue
    assert all(hashlib.sha256(Path(p).read_bytes()).hexdigest()==digest for p,digest in before_sources.items())
    with sqlite3.connect(fixture/"recovered-catalog/catalog.sqlite") as db:
        assert db.execute("PRAGMA user_version").fetchone()[0]==3
        assert db.execute("SELECT count(*) FROM projects WHERE json_extract(payload,'$.archived')=1").fetchone()[0]==3
    git_project=manifest["projects"][0];original=fixture/"volume/vault/git"/f"{git_project['id']}.git";copy=fixture/"copied-bare"
    assert not copy.exists() and copy.parent==fixture
    assert not any(p.is_symlink() for p in original.rglob("*"))
    shutil.copytree(original,copy);(copy/"FIXTURE_COPY_MARKER").write_bytes(b"new corruption copy only")
    with sqlite3.connect(original_catalogue) as db:
        version=json.loads(db.execute("SELECT payload FROM versions WHERE project_id=?",(git_project["id"],)).fetchone()[0])
    reference=Path(version["git_ref"]);assert reference.parts[:3]==("refs","heads","weka") and reference.parts[-1]==version["id"]
    assert (copy/"FIXTURE_COPY_MARKER").read_bytes()==b"new corruption copy only"
    (copy/reference).write_text("0"*40+"\n")
    result,_=run(fixture,"verify-corrupt-copy");assert result["corruption_detected"] and result["original_git_verified"]
    copied_vault=fixture/"volume/copied-vault";assert not copied_vault.exists()
    shutil.copytree(fixture/"volume/vault",copied_vault)
    (copied_vault/"FIXTURE_COPY_MARKER").write_bytes(b"new recovery corruption copy only")
    header=json.loads((copied_vault/"vault.json").read_text());header["path"]=str(copied_vault);(copied_vault/"vault.json").write_text(json.dumps(header)+"\n")
    snapshot=manifest["projects"][1]
    snapshot_manifests=list((copied_vault/"manifests"/snapshot["id"]).glob("*.json"));assert len(snapshot_manifests)==1
    damaged=json.loads(snapshot_manifests[0].read_text());damaged["source_stamp"]["content_digest"]="0"*64;snapshot_manifests[0].write_text(json.dumps(damaged)+"\n")
    result,_=run(fixture,"reject-corrupt-recovery");assert result["corrupt_manifest_refused"] and result["catalogue_not_published"]
    held=subprocess.Popen([str(HELPER),str(fixture),"hold-claimed"],cwd=ROOT,env=env,stdin=subprocess.DEVNULL,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,start_new_session=True)
    try:
        deadline=time.monotonic()+8
        while not (fixture/"claimed-ready.json").exists():
            if time.monotonic()>deadline or held.poll() is not None:raise RuntimeError("Claim marker was not observed")
            time.sleep(.01)
        os.killpg(held.pid,signal.SIGKILL);held.wait(timeout=5)
    finally:
        if held.poll() is None:os.killpg(held.pid,signal.SIGKILL);held.wait(timeout=5)
    result,_=run(fixture,"assert-claimed");assert result["claimed_preserved"] and result["replay_refused"]
    assert hashlib.sha256(original_catalogue.read_bytes()).hexdigest()==before_catalogue
    benchmark=None
    if args.benchmark:
        bench=root/"benchmark";bench.mkdir();run(bench);bm=json.loads((bench/"fixture.json").read_text())
        source=Path(bm["projects"][1]["source"]);assert source.resolve().is_relative_to(bench)
        payload=random.Random(202606).randbytes(4*1024*1024);(source/"model.bin").write_bytes(payload)
        for i in range(100):(source/f"small-{i:03}.txt").write_text(f"synthetic file {i}\n")
        assert sum(p.stat().st_size for p in source.rglob("*") if p.is_file())<=5*1024*1024
        run(bench,"bench-init");measurements={case:[] for case in ["metadata","hash","first","incremental","restore"]}
        for i in range(4):
            (source/"model.bin").write_bytes(payload)
            for case in ["metadata","hash","first","incremental","restore"]:
                if case=="incremental":
                    with (source/"model.bin").open("r+b") as out:out.write(bytes([i+1])*4096)
                _,metric=run(bench,"bench",case,str(i))
                if i:measurements[case].append(metric)
        summaries={case:{"samples":len(rows),"operation_seconds_median":statistics.median(r["operation_seconds"] for r in rows),"operation_seconds_min":min(r["operation_seconds"] for r in rows),"operation_seconds_max":max(r["operation_seconds"] for r in rows),"process_wall_seconds_median":statistics.median(r["process_wall_seconds"] for r in rows),"wait4_max_rss_kib_max":max(r["wait4_max_rss_kib"] for r in rows)} for case,rows in measurements.items()}
        repositories=[]
        for vault in json.loads((bench/"bench-vaults.json").read_text()):
            directory=Path(vault["path"])/"kopia";assert directory.resolve().is_relative_to(bench)
            files=list(directory.rglob("*"));assert not any(p.is_symlink() for p in files)
            regular=[p.stat() for p in files if p.is_file()]
            repositories.append({"file_bytes":sum(s.st_size for s in regular),"allocated_bytes_from_st_blocks":sum(s.st_blocks*512 for s in regular),"two_recorded_versions":True})
        benchmark={"source_binary_bytes":len(payload),"source_binary_sha256":hashlib.sha256(payload).hexdigest(),"small_files":100,"warmups":1,"samples_per_case":3,"cold_cache_claimed":False,"cache_purge":False,"process_metrics_include_startup_and_reaped_children":True,"simultaneous_tree_memory_peak_claimed":False,"io_counters_unit":"kernel blocks, not bytes","repositories_after_two_versions":repositories,"summaries":summaries,"measurements":measurements,"performance_gain_claimed":False}
        (root/"benchmark.json").write_text(json.dumps(benchmark,indent=2)+"\n")
    receipt={"status":"PASS","source_and_original_catalogue_unchanged":True,"recovery":{"schema":3,"projects_archived":True,"original_index_reconstructed":False,"restored_exactly":recovered["restored_exactly"],"new_catalogue":True,"second_physical_computer_tested":False},"corruption":{"copy_only":True,"reference_corruption_detected":True,"corrupt_manifest_refused_before_catalogue_publication":True,"original_git_verified":True},"interruption":{"own_child_group_only":True,"claimed_survived_restart":True,"replay_refused":True},"benchmark_performed":benchmark is not None,"windows_macos_qualified":False,"physical_disk_full_or_power_loss_tested":False}
    (root/"result.json").write_text(json.dumps(receipt,indent=2)+"\n");(root/"process-metrics.json").write_text(json.dumps(records,indent=2)+"\n")
    print(f"PASS: Linux copy-corruption, claimed interruption and recovered catalogue restores; proof {root.relative_to(ROOT)}/result.json")
    if benchmark is not None:print(f"Measured baseline only, no speedup claimed: {root.relative_to(ROOT)}/benchmark.json")


if __name__=="__main__":main()
