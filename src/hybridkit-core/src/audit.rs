//! Audit model.

/// One recorded action.
#[derive(Debug, Clone)]
pub struct AuditEntry {
    pub action: String,
    pub intended: String,
    pub actual: String,
    pub ok: bool,
}

#[derive(Debug)]
pub struct AuditLog {
    entries: Vec<AuditEntry>,
}

impl Default for AuditLog {
    fn default() -> Self {
        Self::new()
    }
}

impl AuditLog {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Read-only view of recorded entries.
    pub fn entries(&self) -> &[AuditEntry] {
        &self.entries
    }

    pub fn record(
        &mut self,
        action: impl Into<String>,
        intended: impl Into<String>,
        actual: impl Into<String>,
        ok: bool,
    ) {
        self.entries.push(AuditEntry {
            action: action.into(),
            intended: intended.into(),
            actual: actual.into(),
            ok,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_intent_and_outcome() {
        let mut log = AuditLog::default();

        log.record("remove-appx", "remove Clipchamp", "removed", true);

        assert_eq!(log.entries().len(), 1);
        assert_eq!(log.entries()[0].action, "remove-appx");
        assert!(log.entries()[0].ok);
    }
}
