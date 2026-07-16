use std::collections::BTreeMap;
use std::time::Duration;

use anyhow::Result;
use app_test_support::TestAppServer;
use app_test_support::create_fake_rollout;
use app_test_support::to_response;
use app_test_support::write_mock_responses_config_toml;
use codex_app_server_protocol::JSONRPCResponse;
use codex_app_server_protocol::RequestId;
use codex_app_server_protocol::ThreadResumeParams;
use codex_app_server_protocol::ThreadResumeResponse;
use codex_app_server_protocol::ThreadStartParams;
use codex_app_server_protocol::ThreadStartResponse;
use codex_app_server_protocol::TurnStartParams;
use codex_app_server_protocol::UserInput;
use codex_core::context::DEFAULT_GIT_ATTRIBUTION;
use codex_core::context::PULL_REQUEST_ATTRIBUTION_MARKER;
use core_test_support::responses;
use pretty_assertions::assert_eq;
use tempfile::TempDir;
use tokio::time::timeout;

const DEFAULT_READ_TIMEOUT: Duration = Duration::from_secs(10);
const COMPACT_PROMPT: &str = "Summarize the conversation.";

#[tokio::test]
async fn workspace_policy_controls_git_attribution_prompt() -> Result<()> {
    let enabled = developer_input_for_workspace_policy(true).await?;
    let disabled = developer_input_for_workspace_policy(false).await?;

    let trailer = format!("Co-authored-by: {DEFAULT_GIT_ATTRIBUTION}");
    assert_eq!(enabled.matches(&trailer).count(), 1);
    assert_eq!(enabled.matches(PULL_REQUEST_ATTRIBUTION_MARKER).count(), 1);
    assert!(!disabled.contains("<git_attribution_policy>"));

    Ok(())
}

#[tokio::test]
async fn resumed_thread_rehydrates_git_attribution_prompt() -> Result<()> {
    let server = responses::start_mock_server().await;
    let response_mock = responses::mount_sse_once(
        &server,
        responses::sse(vec![
            responses::ev_response_created("resp-1"),
            responses::ev_assistant_message("msg-1", "Done"),
            responses::ev_completed("resp-1"),
        ]),
    )
    .await;
    let codex_home = TempDir::new()?;
    write_test_config(codex_home.path(), &server.uri())?;
    let thread_id = create_fake_rollout(
        codex_home.path(),
        "2026-07-15T12-00-00",
        "2026-07-15T12:00:00Z",
        "Saved user message",
        Some("mock_provider"),
        /*git_info*/ None,
    )?;

    let mut app_server = TestAppServer::builder()
        .with_codex_home(codex_home.path())
        .build()
        .await?;
    timeout(DEFAULT_READ_TIMEOUT, app_server.initialize()).await??;

    let resume_id = app_server
        .send_thread_resume_request(ThreadResumeParams {
            thread_id,
            commit_attribution_enabled: Some(true),
            ..Default::default()
        })
        .await?;
    let resume_response: JSONRPCResponse = timeout(
        DEFAULT_READ_TIMEOUT,
        app_server.read_stream_until_response_message(RequestId::Integer(resume_id)),
    )
    .await??;
    let ThreadResumeResponse { thread, .. } = to_response::<ThreadResumeResponse>(resume_response)?;

    send_turn(&mut app_server, &thread.id).await?;

    let developer_input = response_mock
        .single_request()
        .message_input_texts("developer")
        .join("\n");
    assert!(developer_input.contains("<git_attribution_policy>"));
    assert!(developer_input.contains(PULL_REQUEST_ATTRIBUTION_MARKER));

    Ok(())
}

#[tokio::test]
async fn resumed_thread_reconciles_changed_workspace_policy() -> Result<()> {
    let enabled_after_resume = developer_input_after_policy_change(false, true).await?;
    let disabled_after_resume = developer_input_after_policy_change(true, false).await?;

    assert_eq!(
        enabled_after_resume
            .matches("<git_attribution_policy>")
            .count(),
        1
    );
    assert!(!disabled_after_resume.contains("<git_attribution_policy>"));

    Ok(())
}

async fn developer_input_after_policy_change(initial: bool, resumed: bool) -> Result<String> {
    let server = responses::start_mock_server().await;
    let response_mock = responses::mount_sse_sequence(
        &server,
        vec![
            responses::sse(vec![
                responses::ev_response_created("resp-1"),
                responses::ev_assistant_message("msg-1", "Done"),
                responses::ev_completed("resp-1"),
            ]),
            responses::sse(vec![
                responses::ev_response_created("resp-2"),
                responses::ev_assistant_message("msg-2", "Done again"),
                responses::ev_completed("resp-2"),
            ]),
        ],
    )
    .await;
    let codex_home = TempDir::new()?;
    write_test_config(codex_home.path(), &server.uri())?;

    let mut app_server = TestAppServer::builder()
        .with_codex_home(codex_home.path())
        .build()
        .await?;
    timeout(DEFAULT_READ_TIMEOUT, app_server.initialize()).await??;

    let start_id = app_server
        .send_thread_start_request_with_auto_env(ThreadStartParams {
            model: Some("mock-model".to_string()),
            commit_attribution_enabled: Some(initial),
            ..Default::default()
        })
        .await?;
    let start_response: JSONRPCResponse = timeout(
        DEFAULT_READ_TIMEOUT,
        app_server.read_stream_until_response_message(RequestId::Integer(start_id)),
    )
    .await??;
    let ThreadStartResponse { thread, .. } = to_response::<ThreadStartResponse>(start_response)?;
    send_turn(&mut app_server, &thread.id).await?;

    let resume_id = app_server
        .send_thread_resume_request(ThreadResumeParams {
            thread_id: thread.id.clone(),
            commit_attribution_enabled: Some(resumed),
            ..Default::default()
        })
        .await?;
    let resume_response: JSONRPCResponse = timeout(
        DEFAULT_READ_TIMEOUT,
        app_server.read_stream_until_response_message(RequestId::Integer(resume_id)),
    )
    .await??;
    let ThreadResumeResponse { thread, .. } = to_response::<ThreadResumeResponse>(resume_response)?;
    send_turn(&mut app_server, &thread.id).await?;

    let requests = response_mock.requests();
    assert_eq!(requests.len(), 2);
    Ok(requests[1].message_input_texts("developer").join("\n"))
}

async fn developer_input_for_workspace_policy(enabled: bool) -> Result<String> {
    let server = responses::start_mock_server().await;
    let response_mock = responses::mount_sse_once(
        &server,
        responses::sse(vec![
            responses::ev_response_created("resp-1"),
            responses::ev_assistant_message("msg-1", "Done"),
            responses::ev_completed("resp-1"),
        ]),
    )
    .await;
    let codex_home = TempDir::new()?;
    write_test_config(codex_home.path(), &server.uri())?;

    let mut app_server = TestAppServer::builder()
        .with_codex_home(codex_home.path())
        .build()
        .await?;
    timeout(DEFAULT_READ_TIMEOUT, app_server.initialize()).await??;

    let start_id = app_server
        .send_thread_start_request_with_auto_env(ThreadStartParams {
            model: Some("mock-model".to_string()),
            commit_attribution_enabled: Some(enabled),
            ..Default::default()
        })
        .await?;
    let start_response: JSONRPCResponse = timeout(
        DEFAULT_READ_TIMEOUT,
        app_server.read_stream_until_response_message(RequestId::Integer(start_id)),
    )
    .await??;
    let ThreadStartResponse { thread, .. } = to_response::<ThreadStartResponse>(start_response)?;

    send_turn(&mut app_server, &thread.id).await?;

    Ok(response_mock
        .single_request()
        .message_input_texts("developer")
        .join("\n"))
}

async fn send_turn(app_server: &mut TestAppServer, thread_id: &str) -> Result<()> {
    let turn_id = app_server
        .send_turn_start_request(TurnStartParams {
            thread_id: thread_id.to_string(),
            input: vec![UserInput::Text {
                text: "Create a Git artifact".to_string(),
                text_elements: Vec::new(),
            }],
            ..Default::default()
        })
        .await?;
    timeout(
        DEFAULT_READ_TIMEOUT,
        app_server.read_stream_until_response_message(RequestId::Integer(turn_id)),
    )
    .await??;
    timeout(
        DEFAULT_READ_TIMEOUT,
        app_server.read_stream_until_notification_message("turn/completed"),
    )
    .await??;
    Ok(())
}

fn write_test_config(codex_home: &std::path::Path, server_uri: &str) -> std::io::Result<()> {
    write_mock_responses_config_toml(
        codex_home,
        server_uri,
        &BTreeMap::default(),
        1_000_000,
        /*requires_openai_auth*/ None,
        "mock_provider",
        COMPACT_PROMPT,
    )
}
