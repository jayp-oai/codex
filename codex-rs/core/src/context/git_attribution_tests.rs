use pretty_assertions::assert_eq;

use super::GitAttributionPolicy;
use super::PULL_REQUEST_ATTRIBUTION_MARKER;
use crate::context::ContextualUserFragment;

#[test]
fn absent_and_blank_local_values_are_disabled() {
    assert_eq!(
        GitAttributionPolicy::from_config(None),
        GitAttributionPolicy::LocalDisabled
    );
    assert_eq!(
        GitAttributionPolicy::from_config(Some("   ".to_string())),
        GitAttributionPolicy::LocalDisabled
    );
}

#[test]
fn custom_local_value_is_trimmed_and_enabled() {
    assert_eq!(
        GitAttributionPolicy::from_config(Some("  Agent X <agent@example.com>  ".to_string())),
        GitAttributionPolicy::LocalEnabled {
            attribution: "Agent X <agent@example.com>".to_string(),
        }
    );
    assert_eq!(
        GitAttributionPolicy::from_config(Some("Agent X <agent@example.com>".to_string()))
            .workspace_policy_override(),
        None
    );
}

#[test]
fn workspace_policy_uses_default_when_enabled_and_disables_when_disabled() {
    assert_eq!(
        GitAttributionPolicy::LocalEnabled {
            attribution: "Agent X <agent@example.com>".to_string(),
        }
        .with_workspace_policy(true),
        GitAttributionPolicy::WorkspaceEnabled
    );
    assert_eq!(
        GitAttributionPolicy::LocalEnabled {
            attribution: "Agent X <agent@example.com>".to_string(),
        }
        .with_workspace_policy(false),
        GitAttributionPolicy::WorkspaceDisabled
    );
    assert_eq!(
        GitAttributionPolicy::WorkspaceEnabled.workspace_policy_override(),
        Some(true)
    );
    assert_eq!(
        GitAttributionPolicy::WorkspaceDisabled.workspace_policy_override(),
        Some(false)
    );
}

#[test]
fn runtime_refresh_updates_local_policy_and_preserves_workspace_policy() {
    let original_local = GitAttributionPolicy::from_config(Some("Old Agent".to_string()));
    let next_local = GitAttributionPolicy::from_config(Some("New Agent".to_string()));
    assert_eq!(original_local.refreshed_from(&next_local), next_local);

    assert_eq!(
        GitAttributionPolicy::WorkspaceEnabled.refreshed_from(&next_local),
        GitAttributionPolicy::WorkspaceEnabled
    );
    assert_eq!(
        GitAttributionPolicy::WorkspaceEnabled
            .refreshed_from(&GitAttributionPolicy::WorkspaceDisabled),
        GitAttributionPolicy::WorkspaceDisabled
    );
}

#[test]
fn instruction_contains_each_attribution_once_and_guards_existing_artifacts() {
    let rendered = GitAttributionPolicy::LocalEnabled {
        attribution: "Agent X <agent@example.com>".to_string(),
    }
    .instructions()
    .expect("enabled policy should render instructions")
    .render();

    assert_eq!(
        rendered
            .matches("Co-authored-by: Agent X <agent@example.com>")
            .count(),
        1
    );
    assert_eq!(rendered.matches(PULL_REQUEST_ATTRIBUTION_MARKER).count(), 1);
    assert!(rendered.contains("exactly once"));
    assert!(rendered.contains("do not add a duplicate"));
    assert!(rendered.contains("Do not amend existing commits"));
    assert!(rendered.starts_with("<git_attribution_policy>"));
    assert!(rendered.ends_with("</git_attribution_policy>"));
}
