use super::ContextualUserFragment;

pub const DEFAULT_GIT_ATTRIBUTION: &str = "Codex <noreply@openai.com>";
pub const PULL_REQUEST_ATTRIBUTION_MARKER: &str = "🤖 Generated with Codex";

/// Effective prompt-based attribution policy for Git artifacts created by Codex.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum GitAttributionPolicy {
    #[default]
    LocalDisabled,
    LocalEnabled {
        attribution: String,
    },
    WorkspaceEnabled,
    WorkspaceDisabled,
}

impl GitAttributionPolicy {
    /// Resolves an explicit local attribution value.
    ///
    /// An absent or blank value is disabled until a host supplies an enabled
    /// workspace policy. A non-blank value opts into prompt-based attribution.
    pub fn from_config(attribution: Option<String>) -> Self {
        let Some(attribution) = attribution.map(|value| value.trim().to_string()) else {
            return Self::LocalDisabled;
        };
        if attribution.is_empty() {
            Self::LocalDisabled
        } else {
            Self::LocalEnabled { attribution }
        }
    }

    /// Applies the effective workspace policy supplied by the host.
    ///
    /// A supplied workspace policy is authoritative: enabling resolves to the
    /// standard Codex attribution and disabling removes the instructions.
    pub fn with_workspace_policy(self, enabled: bool) -> Self {
        if enabled {
            Self::WorkspaceEnabled
        } else {
            Self::WorkspaceDisabled
        }
    }

    /// Returns a host-supplied workspace decision that must cross a process boundary.
    ///
    /// Local configuration returns `None` so an app-server process can resolve
    /// the same local value without reducing a custom attribution to a boolean.
    pub fn workspace_policy_override(&self) -> Option<bool> {
        match self {
            Self::WorkspaceEnabled => Some(true),
            Self::WorkspaceDisabled => Some(false),
            Self::LocalDisabled | Self::LocalEnabled { .. } => None,
        }
    }

    /// Merges a newly loaded policy into a running thread.
    ///
    /// A new workspace decision replaces everything. Otherwise an existing
    /// workspace decision remains authoritative, while local policy follows
    /// the newly loaded local configuration.
    pub fn refreshed_from(&self, next: &Self) -> Self {
        if next.workspace_policy_override().is_some() || self.workspace_policy_override().is_none()
        {
            next.clone()
        } else {
            self.clone()
        }
    }

    pub fn is_enabled(&self) -> bool {
        matches!(self, Self::LocalEnabled { .. } | Self::WorkspaceEnabled)
    }

    pub fn instructions(&self) -> Option<GitAttributionInstructions> {
        let attribution = match self {
            Self::LocalEnabled { attribution } => attribution.clone(),
            Self::WorkspaceEnabled => DEFAULT_GIT_ATTRIBUTION.to_string(),
            Self::LocalDisabled | Self::WorkspaceDisabled => return None,
        };
        Some(GitAttributionInstructions::new(attribution))
    }
}

/// Developer-policy fragment describing idempotent commit and pull-request attribution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitAttributionInstructions {
    attribution: String,
}

impl GitAttributionInstructions {
    pub fn new(attribution: impl Into<String>) -> Self {
        Self {
            attribution: attribution.into(),
        }
    }
}

impl ContextualUserFragment for GitAttributionInstructions {
    fn role(&self) -> &'static str {
        "developer"
    }

    fn markers(&self) -> (&'static str, &'static str) {
        Self::type_markers()
    }

    fn type_markers() -> (&'static str, &'static str) {
        ("<git_attribution_policy>", "</git_attribution_policy>")
    }

    fn body(&self) -> String {
        let trailer = format!("Co-authored-by: {}", self.attribution);
        format!(
            "\nApply this attribution policy to Git artifacts you create for the current task, regardless of which Git or GitHub tool creates them:\n\n- Commit messages must end with this trailer exactly once:\n  {trailer}\n- Pull request bodies must end with this marker exactly once:\n  {PULL_REQUEST_ATTRIBUTION_MARKER}\n\nPreserve existing message and body content. If the required attribution is already present, do not add a duplicate. Keep one blank line before the commit trailer block or pull request marker. Do not amend existing commits or edit existing pull requests solely to add attribution.\n"
        )
    }
}

#[cfg(test)]
#[path = "git_attribution_tests.rs"]
mod tests;
