use std::sync::Arc;

use codex_core::config::Config;
use codex_core::context::ContextualUserFragment;
use codex_core::context::GitAttributionPolicy;
use codex_extension_api::ConfigContributor;
use codex_extension_api::ContextContributor;
use codex_extension_api::ExtensionData;
use codex_extension_api::ExtensionFuture;
use codex_extension_api::ExtensionRegistryBuilder;
use codex_extension_api::PromptFragment;
use codex_extension_api::ThreadLifecycleContributor;
use codex_extension_api::ThreadStartInput;

#[derive(Clone, Copy, Debug, Default)]
struct GitAttributionExtension;

impl ContextContributor for GitAttributionExtension {
    fn contribute_thread_context<'a>(
        &'a self,
        _session_store: &'a ExtensionData,
        thread_store: &'a ExtensionData,
    ) -> ExtensionFuture<'a, Vec<PromptFragment>> {
        Box::pin(async move {
            thread_store
                .get::<GitAttributionPolicy>()
                .and_then(|policy| policy.instructions())
                .map(|instructions| PromptFragment::developer_policy(instructions.render()))
                .into_iter()
                .collect()
        })
    }
}

impl ThreadLifecycleContributor<Config> for GitAttributionExtension {
    fn on_thread_start<'a>(
        &'a self,
        input: ThreadStartInput<'a, Config>,
    ) -> ExtensionFuture<'a, ()> {
        Box::pin(async move {
            input
                .thread_store
                .insert(input.config.git_attribution_policy.clone());
        })
    }
}

impl ConfigContributor<Config> for GitAttributionExtension {
    fn on_config_changed(
        &self,
        _session_store: &ExtensionData,
        thread_store: &ExtensionData,
        _previous_config: &Config,
        new_config: &Config,
    ) {
        thread_store.insert(new_config.git_attribution_policy.clone());
    }
}

/// Installs prompt-based Git attribution into a host extension registry.
pub fn install(registry: &mut ExtensionRegistryBuilder<Config>) {
    let extension = Arc::new(GitAttributionExtension);
    registry.thread_lifecycle_contributor(extension.clone());
    registry.config_contributor(extension.clone());
    registry.prompt_contributor(extension);
}
