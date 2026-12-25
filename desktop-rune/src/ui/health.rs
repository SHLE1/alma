//! What stops an agent, and setting it going again.

use super::*;

impl Ui {
    /// Has a stopped agent go on once its allowance is back.
    pub fn resume_later(&mut self) {
        let Some(at) = self.current().and_then(|p| p.usage_limit.as_ref()).map(|u| u.reset_at).filter(|at| *at > 0.0) else { return };
        if let Some(l) = &self.link {
            l.post("/api/herdr/schedule-resume", json!({"pane_id": self.sel, "send_at": at, "reason": "usage_limit"}), |s, r, _| s.report(r));
        }
    }

    pub fn dont_resume(&mut self) {
        let path = format!("/api/herdr/schedule-resume?pane_id={}", enc(&self.sel));
        if let Some(l) = &self.link {
            l.run(move |port| crate::net::request(port, "DELETE", &path, None, Duration::from_secs(30)), |s, r, _| s.report(r));
        }
    }

    /// Starts the agent again in its own conversation.
    pub fn restart(&mut self) {
        if let Some(l) = &self.link {
            l.post("/api/herdr/restart-agent", json!({"pane_id": self.sel}), |s, r, _| s.report(r));
        }
    }
}
