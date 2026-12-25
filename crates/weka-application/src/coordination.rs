//! Plans reuse the same prepare/apply path as Desktop. Approval is a separate API.
use super::*;
use weka_database::PlanStore;

#[derive(Clone, Default)]
pub struct AgentScope {
    pub projects: HashSet<String>,
    pub vaults: HashSet<String>,
    pub restore_roots: Vec<PathBuf>,
}
#[derive(Serialize, Deserialize)]
struct DurablePrepared {
    action: Action,
    heads: HashMap<String, String>,
    drive: Option<Drive>,
    preview: Value,
}
#[derive(Serialize)]
pub struct DurablePlanView {
    pub id: String,
    pub status: String,
    pub expires_at_ms: u64,
    pub preview: Value,
    pub reviewed_digest: String,
    pub result: Option<Value>,
}
impl AgentScope {
    fn check(&self, app: &App, action: &Action) -> Result<()> {
        let project = |id: &str| -> Result<()> {
            weka_core::valid_id(id)?;
            if !self.projects.contains(id) {
                return Err(Error::new(
                    "permission_denied",
                    "Project outside agent scope",
                ));
            }
            Ok(())
        };
        let vault = |id: &str| -> Result<()> {
            weka_core::valid_id(id)?;
            if !self.vaults.contains(id) {
                return Err(Error::new("permission_denied", "Vault outside agent scope"));
            }
            Ok(())
        };
        match action {
            Action::Sync {
                projects, vault_id, ..
            } => {
                for id in projects {
                    project(id)?;
                }
                vault(vault_id)?;
            }
            Action::Restore { version_id, target } => {
                let v = app.catalog.version(version_id)?;
                project(&v.project_id)?;
                vault(&v.vault_id)?;
                let parent = target
                    .parent()
                    .ok_or_else(|| Error::new("unsafe_scope", "Restore parent required"))?;
                weka_security::no_symlinks(parent)?;
                let parent = parent.canonicalize()?;
                if !self
                    .restore_roots
                    .iter()
                    .any(|root| parent.starts_with(root))
                {
                    return Err(Error::new(
                        "permission_denied",
                        "Restore target outside approved roots",
                    ));
                }
            }
            Action::Verify { version_id } => {
                let v = app.catalog.version(version_id)?;
                project(&v.project_id)?;
                vault(&v.vault_id)?;
            }
            _ => {
                return Err(Error::new(
                    "permission_denied",
                    "Action is not exposed to agents",
                ));
            }
        }
        Ok(())
    }
}
impl DesktopSession {
    pub fn create_agent_plan(&self, action: Action, scope: &AgentScope) -> Result<Value> {
        if let Action::Sync { message, .. } = &action
            && message.len() > 1024
        {
            return Err(Error::new(
                "invalid_message",
                "Version message exceeds 1024 bytes",
            ));
        }
        scope.check(&self.app()?, &action)?;
        let plan = self.call(Request::Plan { action })?;
        let id = plan["id"]
            .as_str()
            .ok_or_else(|| Error::new("internal", "Plan id missing"))?;
        let expires = plan["expires_at_ms"]
            .as_u64()
            .ok_or_else(|| Error::new("internal", "Plan expiration missing"))?;
        let prepared = self
            .plans
            .lock()
            .map_err(poison)?
            .remove(id)
            .ok_or_else(|| Error::new("plan_missing", "Prepared plan missing"))?;
        let body = DurablePrepared {
            action: prepared.action,
            heads: prepared.heads,
            drive: prepared.drive,
            preview: plan["preview"].clone(),
        };
        PlanStore::open(&self.data_dir, true)?.insert(
            id,
            &serde_json::to_string(&body)?,
            expires,
        )?;
        Ok(
            json!({"plan_id":id,"expires_at_ms":expires,"status":"pending","requires_independent_approval":true}),
        )
    }
    /// For a trusted human surface only. No MCP endpoint calls this method.
    pub fn review_agent_plan(&self, id: &str) -> Result<DurablePlanView> {
        let row = PlanStore::open(&self.data_dir, false)?.get(id)?;
        let body: DurablePrepared = serde_json::from_str(&row.body)?;
        Ok(DurablePlanView {
            id: row.id,
            status: row.status,
            expires_at_ms: row.expires_at_ms,
            preview: body.preview,
            reviewed_digest: row.digest,
            result: row.result.map(|s| serde_json::from_str(&s)).transpose()?,
        })
    }
    pub fn approve_reviewed_agent_plan(&self, id: &str, reviewed_digest: &str) -> Result<()> {
        PlanStore::open(&self.data_dir, false)?.approve(id, reviewed_digest)
    }
    pub fn agent_plan_status(&self, id: &str, scope: &AgentScope) -> Result<Value> {
        let row = PlanStore::open(&self.data_dir, false)?.get(id)?;
        let body: DurablePrepared = serde_json::from_str(&row.body)?;
        scope.check(&self.app()?, &body.action)?;
        Ok(
            json!({"plan_id":id,"status":row.status,"expired":weka_core::now_ms()? >= row.expires_at_ms,"expires_at_ms":row.expires_at_ms,"result":row.result.map(|s|serde_json::from_str::<Value>(&s)).transpose()?}),
        )
    }
    pub fn execute_agent_plan(
        &self,
        id: &str,
        scope: &AgentScope,
        expected_kind: &str,
    ) -> Result<Value> {
        let store = PlanStore::open(&self.data_dir, false)?;
        let row = store.get(id)?;
        let body: DurablePrepared = serde_json::from_str(&row.body)?;
        let matches_kind = match (&body.action, expected_kind) {
            (Action::Sync { projects, .. }, "sync_project") => projects.len() == 1,
            (Action::Sync { .. }, "sync_all_projects") => true,
            (Action::Restore { .. }, "restore_version") => true,
            (Action::Verify { .. }, "verify_backup") => true,
            _ => false,
        };
        if !matches_kind {
            return Err(Error::new(
                "plan_action_mismatch",
                "Plan does not match this execution tool",
            ));
        }
        scope.check(&self.app()?, &body.action)?;
        store.claim(id, &row.digest)?;
        let remaining = row.expires_at_ms.saturating_sub(weka_core::now_ms()?);
        if remaining == 0 {
            store.finish(id, "failed", "{\"error\":{\"code\":\"plan_expired\"}}")?;
            return Err(Error::new("plan_expired", "Plan expired after claim"));
        }
        let token = weka_core::id();
        let expected_results = match &body.action {
            Action::Sync { projects, .. } => Some(projects.len()),
            _ => None,
        };
        self.plans.lock().map_err(poison)?.insert(
            token.clone(),
            Prepared {
                created: Instant::now() - Duration::from_millis(120_000 - remaining.min(120_000)),
                action: body.action,
                heads: body.heads,
                drive: body.drive,
            },
        );
        let result = self.call(Request::Apply {
            plan_id: token.clone(),
        });
        self.plans.lock().map_err(poison)?.remove(&token);
        // Do not leave an executable in-memory plan after any failed invocation.
        // A claimed durable plan is never automatically re-queued after a crash.
        match result {
            Ok(value) => {
                let output = if let Some(results) = value["results"].as_array() {
                    let rows:Vec<_>=results.iter().map(|item|{
                        if let Some(code)=item["error"]["code"].as_str(){json!({"project_id":item["project_id"],"error":{"code":code}})}
                        else{json!({"project_id":item["project_id"],"job_id":item["job"]["id"],"version_id":item["job"]["version"]["id"],"state":item["job"]["state"]})}
                    }).collect();
                    json!({"results":rows})
                } else {
                    json!({"restored":value["restored"],"integrity_verified":value["integrity_verified"]})
                };
                let partial = value["cancelled"] == true
                    || output["results"].as_array().is_some_and(|rows| {
                        expected_results.is_some_and(|count| rows.len() != count)
                            || rows
                                .iter()
                                .any(|r| r.get("error").is_some() || r["state"] != "verified")
                    });
                store.finish(
                    id,
                    if partial { "partial" } else { "completed" },
                    &output.to_string(),
                )?;
                Ok(
                    json!({"plan_id":id,"status":if partial{"partial"}else{"completed"},"result":output}),
                )
            }
            Err(error) => {
                store.finish(
                    id,
                    "failed",
                    &json!({"error":{"code":error.code}}).to_string(),
                )?;
                Err(error)
            }
        }
    }
}
