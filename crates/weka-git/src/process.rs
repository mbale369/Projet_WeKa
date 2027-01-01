//! Stops a Git command together with every program it started. Git delegates
//! copies to helpers that would otherwise keep writing and hold the disk busy.
use std::time::Duration;
use tokio::process::Child;

pub(crate) async fn stop(child: &mut Child) {
    #[cfg(target_os = "linux")]
    if let Some(root) = child.id() {
        linux::stop_tree(root).await;
    }
    let _ = tokio::time::timeout(Duration::from_secs(5), child.kill()).await;
}
#[cfg(target_os = "linux")]
mod linux {
    use rustix::process::{Pid, Signal, kill_process};
    use std::{collections::HashMap, time::Duration};
    struct Entry {
        parent: u32,
        started: u64,
    }
    /// Live processes; finished ones that only wait to be collected are left out.
    fn processes() -> HashMap<u32, Entry> {
        let Ok(list) = std::fs::read_dir("/proc") else {
            return HashMap::new();
        };
        list.flatten()
            .filter_map(|entry| {
                let pid = entry.file_name().to_str()?.parse().ok()?;
                let stat = std::fs::read(entry.path().join("stat")).ok()?;
                let stat = String::from_utf8_lossy(&stat);
                // The name may contain anything, so fields start after the last ')'.
                let fields = stat.rsplit_once(')')?.1.split_whitespace();
                let fields = fields.collect::<Vec<_>>();
                if matches!(*fields.first()?, "Z" | "X") {
                    return None;
                }
                let parent = fields.get(1)?.parse().ok()?;
                let started = fields.get(19)?.parse().ok()?;
                Some((pid, Entry { parent, started }))
            })
            .collect()
    }
    /// Asks first, so that Git removes its locks and partial files, then forces after 5 s.
    pub async fn stop_tree(root: u32) {
        let mut known: HashMap<u32, u64> = HashMap::new();
        if let Some(process) = processes().get(&root) {
            known.insert(root, process.started);
        }
        for round in 0..300 {
            let live = processes();
            // A start time tells a reused number from the original process.
            known.retain(|pid, started| live.get(pid).is_some_and(|p| p.started == *started));
            loop {
                let found = live
                    .iter()
                    .filter(|(pid, p)| !known.contains_key(pid) && known.contains_key(&p.parent))
                    .map(|(pid, p)| (*pid, p.started))
                    .collect::<Vec<_>>();
                if found.is_empty() {
                    break;
                }
                known.extend(found);
            }
            if known.is_empty() {
                return;
            }
            if round == 0 || round >= 50 {
                let signal = if round == 0 {
                    Signal::TERM
                } else {
                    Signal::KILL
                };
                for pid in known.keys() {
                    if let Some(pid) = i32::try_from(*pid).ok().and_then(Pid::from_raw) {
                        let _ = kill_process(pid, signal);
                    }
                }
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}
#[cfg(all(test, target_os = "linux"))]
mod tests {
    use std::{os::unix::fs::PermissionsExt, path::Path, time::Instant};
    /// A stand-in for Git whose helper would outlive it by five minutes.
    #[test]
    fn a_time_limit_stops_the_helpers_too() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.weka-test-runs")
            .canonicalize()
            .unwrap()
            .join(format!("process-{}", weka_core::id()));
        std::fs::create_dir(&root).unwrap();
        let script = root.join("git");
        // The middle shell ignores the polite request: only force stops it.
        let body = "#!/bin/sh\n/bin/sh -c 'trap \"\" TERM; echo $$ > stubborn; while :; do sleep 300; done' &\nsleep 300 &\necho $! > polite\nwait\n";
        std::fs::write(&script, body).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let git = crate::Git::new(script.canonicalize().unwrap()).unwrap();
        let started = Instant::now();
        let error = git.run_for(&root, &[], 1).unwrap_err();
        assert_eq!(error.code, "git_timeout");
        assert!(started.elapsed().as_secs() < 20);
        for name in ["polite", "stubborn"] {
            let pid = std::fs::read_to_string(root.join(name)).unwrap();
            let stat = std::fs::read_to_string(format!("/proc/{}/stat", pid.trim()));
            assert!(
                stat.map_or(true, |s| s.contains(") Z ")),
                "{name} still runs"
            );
        }
    }
    #[test]
    fn the_time_limit_follows_the_size() {
        assert_eq!(crate::transfer_seconds(0), 120);
        // 543 MiB took 149 s on a real memory card.
        assert!(crate::transfer_seconds(543 << 20) > 149 * 4);
    }
}
