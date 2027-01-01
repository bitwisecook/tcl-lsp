// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Native Rust MCP server for the tcl-lsp analysis engine.
//!
//! Built on the official [`rmcp`] SDK (`JSON-RPC` 2.0 over stdio or Streamable HTTP). Every tool
//! handler calls the Rust analysis crates (`tcl-lsp-core`, `tcl-compiler`,
//! `tcl-registry`) **directly**. The tool set + wire results are kept stable so
//! existing MCP clients are unaffected.

use std::io::Write as _;
use std::sync::Arc;

use rmcp::ServiceExt;
use rmcp::handler::server::ServerHandler;
use rmcp::model::{
    CacheScope, CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ErrorData,
    GetSkillRequestParams, GetSkillResult, ListResourcesResult, ListSkillsResult, ListToolsResult,
    PaginatedRequestParams, ProtocolVersion, ReadResourceRequestParams, ReadResourceResponse,
    ReadResourceResult, Resource, ResourceContents, ServerCapabilities, ServerConfig, Skill,
    SkillFrontmatter, SkillResource, SkillResources, Tool,
};
use rmcp::service::{RequestContext, RoleServer};
use rmcp::transport::stdio;
use serde_json::{Value, json};

mod bigip;
mod datagroup;
mod diag_meta;
mod environment;
mod fakecmp;
mod http;
mod irule_gen;
mod irule_test;
mod spec_import;
mod spectcl;
mod tk;
mod tools;
mod xc;

#[derive(Clone)]
struct TclMcp {
    dialect: Arc<std::sync::Mutex<String>>,
}

impl Default for TclMcp {
    fn default() -> Self {
        Self {
            dialect: tools::new_session_dialect(),
        }
    }
}

const GUIDANCE_URI: &str = "skill://tcl-analysis/SKILL.md";
const GUIDANCE: &str = include_str!("../../../ai/mcp/tcl-analysis/SKILL.md");
const GUIDANCE_NAME: &str = "tcl-analysis";
const GUIDANCE_DESCRIPTION: &str = "Analyse Tcl and BIG-IP iRules with tcl-LSP diagnostics.";

fn analysis_skill() -> Skill {
    Skill::new(
        GUIDANCE_URI,
        SkillFrontmatter::new(GUIDANCE_NAME, GUIDANCE_DESCRIPTION),
        SkillResources::Files(vec![SkillResource::from_bytes(
            GUIDANCE_URI,
            GUIDANCE.as_bytes(),
        )]),
    )
}

impl ServerHandler for TclMcp {
    fn get_info(&self) -> ServerConfig {
        let mut info = ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_resources()
                .enable_skills()
                .build(),
        )
        .with_instructions(instructions());
        // Keep a stable server identity so existing MCP clients see no change.
        "tcl-lsp".clone_into(&mut info.server_info.name);
        // The release version from the tag, not the manifest's 0.1.0.
        tcl_version::VERSION.clone_into(&mut info.server_info.version);
        info
    }

    fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> impl Future<Output = Result<ListResourcesResult, ErrorData>> {
        let mut result = ListResourcesResult::with_all_items(vec![
            Resource::new(GUIDANCE_URI, GUIDANCE_NAME)
                .with_description(GUIDANCE_DESCRIPTION)
                .with_mime_type("text/markdown"),
        ]);
        if supports_cache_hints(&context) {
            result.ttl_ms = Some(0);
            result.cache_scope = Some(CacheScope::Public);
        }
        std::future::ready(Ok(result))
    }

    fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> impl Future<Output = Result<ReadResourceResponse, ErrorData>> {
        std::future::ready(if request.uri == GUIDANCE_URI {
            Ok(ReadResourceResult::new(vec![
                ResourceContents::text(GUIDANCE, GUIDANCE_URI).with_mime_type("text/markdown"),
            ])
            .into())
        } else {
            Err(ErrorData::resource_not_found("Unknown resource", None))
        })
    }

    fn list_skills(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> impl Future<Output = Result<ListSkillsResult, ErrorData>> {
        let mut result = ListSkillsResult::with_all_items(vec![analysis_skill()]);
        if supports_cache_hints(&context) {
            result.ttl_ms = Some(0);
            result.cache_scope = Some(CacheScope::Public);
        }
        std::future::ready(Ok(result))
    }

    fn get_skill(
        &self,
        request: GetSkillRequestParams,
        context: RequestContext<RoleServer>,
    ) -> impl Future<Output = Result<GetSkillResult, ErrorData>> {
        std::future::ready(if request.uri == GUIDANCE_URI {
            let mut result = GetSkillResult::new(analysis_skill());
            if supports_cache_hints(&context) {
                result.ttl_ms = Some(0);
                result.cache_scope = Some(CacheScope::Public);
            }
            Ok(result)
        } else {
            Err(ErrorData::invalid_params("Unknown skill", None))
        })
    }

    fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> impl Future<Output = Result<ListToolsResult, ErrorData>> {
        let tools = tools::tool_schemas()
            .into_iter()
            .map(|(name, description, schema)| {
                let object = match schema {
                    Value::Object(map) => map,
                    _ => serde_json::Map::new(),
                };
                let tool = Tool::new(name, description, Arc::new(object));
                match tools::diagnostic_output_schema(name) {
                    Some(schema) => tool.with_raw_output_schema(Arc::new(schema)),
                    None => tool,
                }
            })
            .collect();
        std::future::ready(Ok(tool_list_result(tools, supports_cache_hints(&context))))
    }

    fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> impl Future<Output = Result<CallToolResponse, ErrorData>> {
        // rmcp 3 widened the `call_tool` return type from `CallToolResult` to
        // the `CallToolResponse` enum, so a handler can also answer
        // "input required" or "task materialised". Every tool here answers
        // synchronously, so they all take the `Complete` arm — which is what
        // `From<CallToolResult>` gives.
        let args = request.arguments.map_or_else(|| json!({}), Value::Object);
        let result = tools::with_session_dialect(Arc::clone(&self.dialect), || {
            tools::dispatch(&request.name, &args)
        });
        std::future::ready(match result {
            Some(result) => {
                let response = if tools::has_structured_diagnostics(&request.name) {
                    CallToolResult::structured(result)
                } else {
                    CallToolResult::success(vec![ContentBlock::text(result.to_string())])
                };
                Ok(response.into())
            }
            None => Ok(CallToolResult::error(vec![ContentBlock::text(
                json!({ "error": format!("Unknown tool: {}", request.name) }).to_string(),
            )])
            .into()),
        })
    }
}

/// The server blurb clients show before any tool call — the selectable
/// environments named by their compact `short_name` labels, read from the live
/// registry so a new environment advertises itself here without an edit.
fn instructions() -> String {
    let selectable = tcl_registry::model::selectable_environments();
    let families: Vec<&str> = selectable
        .iter()
        .map(|environment| environment.short_name.as_ref())
        .collect();
    format!(
        "Static analysis of every selectable Tcl dialect ({}): graphs, dataflow/SSA, \
         refactors, optimiser, WASM, dialect detection — served natively over the Rust engine.",
        families.join(", ")
    )
}

fn tool_list_result(tools: Vec<Tool>, supports_cache_hints: bool) -> ListToolsResult {
    let mut result = ListToolsResult::with_all_items(tools);
    if supports_cache_hints {
        // MCP 2026-07-28 requires both cache fields on list results.  The tool
        // catalogue is static and contains no user-specific data, but keep a
        // zero TTL so clients continue to refresh it exactly as they did for
        // older protocol revisions.
        result.ttl_ms = Some(0);
        result.cache_scope = Some(CacheScope::Public);
    }
    result
}

fn supports_cache_hints(context: &RequestContext<RoleServer>) -> bool {
    context
        .protocol_version()
        .is_some_and(|version| version >= ProtocolVersion::V_2026_07_28)
}

/// Every Tokio worker thread's stack budget — see the matching constant
/// and doc comment in `tcl-lsp-server/src/main.rs` for why this must be
/// generous: the analyser's and CFG builder's depth-capped recursions
/// (256 levels) need more stack than Tokio's 2 MiB worker-thread default
/// provides, and MCP tool handlers run analysis the same way the LSP
/// server does.
const WORKER_STACK_SIZE: usize = 64 * 1024 * 1024;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let options = <http::Options as clap::Parser>::parse();
    if options.licences {
        std::io::stdout().write_all(tcl_cli::THIRD_PARTY_NOTICES.as_bytes())?;
        return Ok(());
    }
    let config = options.validate()?;
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_stack_size(WORKER_STACK_SIZE)
        .build()?
        .block_on(async move {
            match config {
                Some(config) => http::serve(config).await,
                None => serve_stdio().await,
            }
        })
}

async fn serve_stdio() -> Result<(), Box<dyn std::error::Error>> {
    let service = TclMcp::default().serve(stdio()).await?;
    service.waiting().await?;
    Ok(())
}

#[cfg(test)]
mod protocol_tests {
    use super::*;
    use tcl_dialect::model::EnvironmentRegistry;

    #[test]
    fn instructions_name_every_selectable_environment() {
        let text = instructions();
        for environment in EnvironmentRegistry::compiled_selectable() {
            assert!(text.contains(environment.short_name.as_ref()), "{text}");
        }
        assert!(text.contains("Jim"), "{text}");
    }

    #[test]
    fn tool_list_cache_hints_follow_the_negotiated_protocol() {
        let modern = serde_json::to_value(tool_list_result(Vec::new(), true)).unwrap();
        assert_eq!(modern["resultType"], "complete");
        assert_eq!(modern["ttlMs"], 0);
        assert_eq!(modern["cacheScope"], "public");

        let legacy = serde_json::to_value(tool_list_result(Vec::new(), false)).unwrap();
        assert!(legacy.get("ttlMs").is_none());
        assert!(legacy.get("cacheScope").is_none());
    }
}
