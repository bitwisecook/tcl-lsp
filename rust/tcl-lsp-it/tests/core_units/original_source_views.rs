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

use tcl_ide_model::publication::OriginalSourceViewPublication;
use tcl_ide_names::declarations::OriginalDeclarationDocument;
use tcl_ide_names::original_source_views::{
    OriginalSourceViewDeclaration, OriginalSourceViewDocument,
    conditional_external_autoload_header, conditional_external_autoload_requests,
    cursor_publications, prepare, references,
};
use tcl_lexer::Span;

mod nested_procedure_navigation_tests {
    use super::*;
    use tcl_diagnostics::analyser::{Analyser, AnalysisResult};

    fn select(
        source: &str,
        analysis: &AnalysisResult,
        offset: u32,
    ) -> Option<OriginalSourceViewDeclaration> {
        let publication = OriginalSourceViewPublication::retain(1_u8);
        let inventory = [OriginalSourceViewDocument {
            publication: &publication,
            document: OriginalDeclarationDocument {
                uri: "file:///host-naming.tcl",
                source,
                analysis,
            },
            region: None,
            ancestors: &[],
        }];
        prepare(&publication, offset, &inventory)
    }

    #[test]
    fn nested_procedure_navigation_keeps_its_original_operand_horizon() {
        super::super::install_surfaces();
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
            for source in [
                "proc host_old {value} { return $value }\nlist \"🧪 café\"; puts [host_old 7]\n",
                "proc host_old {value} {return $value}\nputs [list [host_old 7]]\n",
                "proc host_old {value} {return $value}\nputs [host_old 7] $later\n",
            ] {
                let analysis = Analyser::new().analyse(source, dialect);
                let offset = u32::try_from(source.find("host_old 7").unwrap()).unwrap();
                let selected = select(source, &analysis, offset).expect(source);
                assert_eq!(&source[selected.identity.span().as_range()], "host_old");
                assert_eq!(selected.identity.span().start(), 5);
                let call = tcl_binding::registry_invocation::source_structure::source_original_procedure_call_at(
                    source, &analysis, offset,
                ).unwrap();
                assert_eq!(call.uncertain_operations(), []);
                assert!(!call.has_lookup_operand_effects());
                let independent = Analyser::new().analyse(source, dialect);
                assert!(call.declaration(&independent).is_none());
                let changed = source.replace("host_old 7", "host_old 8");
                assert!(select(&changed, &analysis, offset).is_none());
            }
        }
    }

    #[test]
    fn nested_procedure_navigation_preserves_prior_channel_write_debt() {
        super::super::install_surfaces();
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
            for payload in ["\"🧪 café\"", "\"ascii\""] {
                let source = format!(
                    "proc host_old {{value}} {{ return $value }}\nputs {payload}; puts [host_old 7]\n"
                );
                let analysis = Analyser::new().analyse(&source, dialect);
                let offset = u32::try_from(source.find("host_old 7").unwrap()).unwrap();
                let call = tcl_binding::registry_invocation::source_structure::source_original_procedure_call_at(
                    &source, &analysis, offset,
                ).unwrap();
                let declaration = call.declaration(&analysis).unwrap();
                assert_eq!(declaration.name_input().bytes(), b"host_old");
                assert!(!call.has_lookup_operand_effects());
                let [earlier] = call.uncertain_operations() else {
                    panic!("expected the earlier channel write's unresolved effects");
                };
                assert_eq!(earlier.len(), 2);
                assert_eq!(earlier[0].bytes(), b"puts");
                assert_eq!(earlier[1].bytes(), payload.as_bytes());
                let earlier_offset = source.find("\nputs ").unwrap() + 1;
                assert_eq!(
                    earlier[0].span().start(),
                    u32::try_from(earlier_offset).unwrap()
                );
                assert!(select(&source, &analysis, offset).is_none());
            }
        }
    }

    #[test]
    fn nested_procedure_navigation_retains_earlier_operand_and_parent_debts() {
        super::super::install_surfaces();
        for source in [
            "proc host_old {value} {return $value}\nputs $earlier [host_old 7]\n",
            "proc host_old {value} {return $value}\nputs $earlier(index) [host_old 7]\n",
            "proc host_old {value} {return $value}\nputs [opaque] [host_old 7]\n",
            "proc host_old {value} {return $value}\nputs [rename host_old removed; host_old 7]\n",
            "proc host_old {value} {return $value}\nputs [host_old [opaque]]\n",
        ] {
            let analysis = Analyser::new().analyse(source, "tcl8.6");
            let offset = u32::try_from(source.rfind("host_old ").unwrap()).unwrap();
            assert!(select(source, &analysis, offset).is_none(), "{source}");
        }
        let source = "proc host_old {value} {return $value}\nputs [host_old 7]; host_old 8\n";
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let offset = u32::try_from(source.rfind("host_old 8").unwrap()).unwrap();
        assert!(select(source, &analysis, offset).is_none());
    }
}

mod region_call_cursor_tests {
    use super::*;
    use tcl_binding::command_binding::OriginalSourceConditionalRegion;
    use tcl_diagnostics::analyser::{Analyser, AnalysisResult};
    use tcl_ide_assist::source_view_hover::{
        documentation_hover, hover_publications, procedure_hover,
    };

    const CHILD: &str = "proc helper {} {}";

    fn fixture(
        source: &str,
    ) -> (
        AnalysisResult,
        AnalysisResult,
        OriginalSourceConditionalRegion,
        AnalysisResult,
    ) {
        let parent = Analyser::new().analyse(source, "tcl8.6");
        let load =
            tcl_binding::registry_invocation::source_structure::original_project_source_load_at(
                source, &parent, 0,
            )
            .unwrap();
        let point = load.source_point_entry(&parent).unwrap();
        let child = Analyser::new()
            .analyse_with_source_point_entry(CHILD, "tcl8.6", &point)
            .unwrap();
        let continuation = load.conditional_continuation(&parent, &child).unwrap();
        let regions = continuation.source_regions(&parent, &child).unwrap();
        let region = regions.regions()[0].clone();
        let caller = Analyser::new()
            .analyse_source_region(&region, &parent, &child)
            .unwrap();
        (parent, child, region, caller)
    }

    #[test]
    fn special_variable_documentation_selects_its_owned_suffix_command() {
        super::super::install_surfaces();
        let source = "source child.tcl; puts $::env(PATH)";
        let (parent, child, region, caller) = fixture(source);
        let root = OriginalSourceViewPublication::retain(1_u8);
        let loaded = OriginalSourceViewPublication::retain(2_u8);
        let suffix = OriginalSourceViewPublication::retain(3_u8);
        let ancestors = [loaded.clone(), root.clone()];
        let inventory = [
            OriginalSourceViewDocument {
                publication: &root,
                document: OriginalDeclarationDocument {
                    uri: "file:///main.tcl",
                    source,
                    analysis: &parent,
                },
                region: None,
                ancestors: &[],
            },
            OriginalSourceViewDocument {
                publication: &loaded,
                document: OriginalDeclarationDocument {
                    uri: "file:///child.tcl",
                    source: CHILD,
                    analysis: &child,
                },
                region: None,
                ancestors: &[],
            },
            OriginalSourceViewDocument {
                publication: &suffix,
                document: OriginalDeclarationDocument {
                    uri: "file:///main.tcl",
                    source,
                    analysis: &caller,
                },
                region: Some(&region),
                ancestors: &ancestors,
            },
        ];
        let cursor = u32::try_from(source.find("env(PATH)").unwrap() + 1).unwrap();
        assert_eq!(
            hover_publications("file:///main.tcl", cursor, &inventory),
            Some(vec![suffix.clone()])
        );
        let hover = documentation_hover(&suffix, cursor, &inventory).unwrap();
        assert!(hover.value.contains("env"));
        assert!(
            hover
                .value
                .contains("binding, availability and the current value are unresolved")
        );
        assert!(documentation_hover(&loaded, cursor, &inventory).is_none());
    }

    #[test]
    fn procedure_hover_requires_selected_publication_and_original_metadata_owner() {
        super::super::install_surfaces();
        let source = "source child.tcl; helper";
        let (parent, child, region, caller) = fixture(source);
        let root = OriginalSourceViewPublication::retain(1_u8);
        let loaded = OriginalSourceViewPublication::retain(2_u8);
        let suffix = OriginalSourceViewPublication::retain(3_u8);
        let ancestors = [loaded.clone(), root.clone()];
        let mut inventory = vec![
            OriginalSourceViewDocument {
                publication: &root,
                document: OriginalDeclarationDocument {
                    uri: "file:///main.tcl",
                    source,
                    analysis: &parent,
                },
                region: None,
                ancestors: &[],
            },
            OriginalSourceViewDocument {
                publication: &loaded,
                document: OriginalDeclarationDocument {
                    uri: "file:///child.tcl",
                    source: CHILD,
                    analysis: &child,
                },
                region: None,
                ancestors: &[],
            },
            OriginalSourceViewDocument {
                publication: &suffix,
                document: OriginalDeclarationDocument {
                    uri: "file:///main.tcl",
                    source,
                    analysis: &caller,
                },
                region: Some(&region),
                ancestors: &ancestors,
            },
        ];
        let offset = u32::try_from(source.rfind("helper").unwrap()).unwrap();
        let selected = prepare(&suffix, offset, &inventory).unwrap();
        let hover = procedure_hover(&selected, &inventory).unwrap();
        assert!(hover.value.contains("Conditional source declaration"));
        assert!(hover.value.contains("proc ::helper {}"));
        let foreign = Analyser::new().analyse(CHILD, "tcl8.6");
        inventory[1].document.analysis = &foreign;
        assert!(procedure_hover(&selected, &inventory).is_none());
        inventory[1].document.analysis = &child;
        inventory[1].document.source = "proc another {} {}";
        assert!(procedure_hover(&selected, &inventory).is_none());
        inventory[1].document.source = CHILD;
        let mismatched = OriginalSourceViewDeclaration {
            publication: suffix.clone(),
            identity: selected.identity.clone(),
        };
        assert!(procedure_hover(&mismatched, &inventory).is_none());
        inventory.push(OriginalSourceViewDocument {
            publication: &loaded,
            document: OriginalDeclarationDocument {
                uri: "file:///child.tcl",
                source: CHILD,
                analysis: &child,
            },
            region: None,
            ancestors: &[],
        });
        assert!(procedure_hover(&selected, &inventory).is_none());
    }

    #[test]
    fn region_call_cursor_uses_retained_call_after_reporting_rows_clear() {
        super::super::install_surfaces();
        let source = "source child.tcl; helper";
        let (parent, child, region, caller) = fixture(source);
        let root = OriginalSourceViewPublication::retain(1_u8);
        let loaded = OriginalSourceViewPublication::retain(2_u8);
        let suffix = OriginalSourceViewPublication::retain(3_u8);
        let ancestors = [loaded.clone(), root.clone()];
        let inventory = [
            OriginalSourceViewDocument {
                publication: &root,
                document: OriginalDeclarationDocument {
                    uri: "file:///main.tcl",
                    source,
                    analysis: &parent,
                },
                region: None,
                ancestors: &[],
            },
            OriginalSourceViewDocument {
                publication: &loaded,
                document: OriginalDeclarationDocument {
                    uri: "file:///child.tcl",
                    source: CHILD,
                    analysis: &child,
                },
                region: None,
                ancestors: &[],
            },
            OriginalSourceViewDocument {
                publication: &suffix,
                document: OriginalDeclarationDocument {
                    uri: "file:///main.tcl",
                    source,
                    analysis: &caller,
                },
                region: Some(&region),
                ancestors: &ancestors,
            },
        ];
        let offset = u32::try_from(source.rfind("helper").unwrap()).unwrap();
        assert_eq!(
            cursor_publications("file:///main.tcl", offset, &inventory),
            Some(vec![suffix.clone()])
        );
        let selected = prepare(&suffix, offset, &inventory).unwrap();
        assert_eq!(selected.publication, loaded);
        assert_eq!(&CHILD[selected.identity.span().as_range()], "helper");
        assert_eq!(
            cursor_publications("file:///main.tcl", 0, &inventory),
            Some(vec![root])
        );

        let changed = "source other.tcl; helper";
        let stale = [OriginalSourceViewDocument {
            publication: &suffix,
            document: OriginalDeclarationDocument {
                uri: "file:///main.tcl",
                source: changed,
                analysis: &caller,
            },
            region: Some(&region),
            ancestors: &ancestors,
        }];
        assert!(cursor_publications("file:///main.tcl", offset, &stale).is_none());
        let foreign = Analyser::new().analyse(source, "tcl8.6");
        let foreign = [OriginalSourceViewDocument {
            publication: &suffix,
            document: OriginalDeclarationDocument {
                uri: "file:///main.tcl",
                source,
                analysis: &foreign,
            },
            region: Some(&region),
            ancestors: &ancestors,
        }];
        assert!(cursor_publications("file:///main.tcl", offset, &foreign).is_none());
    }

    #[test]
    fn region_cursor_claim_cannot_donate_target_or_clear_earlier_debt() {
        super::super::install_surfaces();
        for source in [
            "source child.tcl; helper",
            "source child.tcl; opaque; helper",
        ] {
            let (parent, child, region, caller) = fixture(source);
            let root = OriginalSourceViewPublication::retain(1_u8);
            let loaded = OriginalSourceViewPublication::retain(2_u8);
            let suffix = OriginalSourceViewPublication::retain(3_u8);
            let ancestors = [loaded.clone(), root];
            let load = tcl_binding::registry_invocation::source_structure::original_project_source_load_at(source, &parent, 0).unwrap();
            let point = load.source_point_entry(&parent).unwrap();
            let foreign = Analyser::new()
                .analyse_with_source_point_entry(CHILD, "tcl8.6", &point)
                .unwrap();
            let inventory = [
                OriginalSourceViewDocument {
                    publication: &loaded,
                    document: OriginalDeclarationDocument {
                        uri: "file:///child.tcl",
                        source: CHILD,
                        analysis: &foreign,
                    },
                    region: None,
                    ancestors: &[],
                },
                OriginalSourceViewDocument {
                    publication: &suffix,
                    document: OriginalDeclarationDocument {
                        uri: "file:///main.tcl",
                        source,
                        analysis: &caller,
                    },
                    region: Some(&region),
                    ancestors: &ancestors,
                },
            ];
            let offset = u32::try_from(source.rfind("helper").unwrap()).unwrap();
            assert!(prepare(&suffix, offset, &inventory).is_none());
            if source.contains("opaque") {
                let inventory = [
                    OriginalSourceViewDocument {
                        publication: &loaded,
                        document: OriginalDeclarationDocument {
                            uri: "file:///child.tcl",
                            source: CHILD,
                            analysis: &child,
                        },
                        region: None,
                        ancestors: &[],
                    },
                    OriginalSourceViewDocument {
                        publication: &suffix,
                        document: OriginalDeclarationDocument {
                            uri: "file:///main.tcl",
                            source,
                            analysis: &caller,
                        },
                        region: Some(&region),
                        ancestors: &ancestors,
                    },
                ];
                assert!(prepare(&suffix, offset, &inventory).is_none());
            }
        }
    }

    #[test]
    fn deferred_region_body_call_retains_its_selected_caller_owner() {
        super::super::install_surfaces();
        let source = "source child.tcl; proc run {} {puts [helper]}";
        let (parent, child, region, caller) = fixture(source);
        let root = OriginalSourceViewPublication::retain(1_u8);
        let loaded = OriginalSourceViewPublication::retain(2_u8);
        let suffix = OriginalSourceViewPublication::retain(3_u8);
        let ancestors = [loaded.clone(), root.clone()];
        let inventory = [
            OriginalSourceViewDocument {
                publication: &root,
                document: OriginalDeclarationDocument {
                    uri: "file:///main.tcl",
                    source,
                    analysis: &parent,
                },
                region: None,
                ancestors: &[],
            },
            OriginalSourceViewDocument {
                publication: &loaded,
                document: OriginalDeclarationDocument {
                    uri: "file:///child.tcl",
                    source: CHILD,
                    analysis: &child,
                },
                region: None,
                ancestors: &[],
            },
            OriginalSourceViewDocument {
                publication: &suffix,
                document: OriginalDeclarationDocument {
                    uri: "file:///main.tcl",
                    source,
                    analysis: &caller,
                },
                region: Some(&region),
                ancestors: &ancestors,
            },
        ];
        let offset = u32::try_from(source.rfind("helper").unwrap()).unwrap();
        assert!(!region.owns_original_command_at(&caller, offset));
        let calls = region.original_procedure_calls(&caller).unwrap();
        let call = calls
            .iter()
            .find(|call| call.original_words()[0].span().start() == offset)
            .unwrap();
        assert!(call.is_future_body());
        assert!(region.owns_original_procedure_call(&caller, call));
        assert_eq!(
            cursor_publications("file:///main.tcl", offset, &inventory),
            Some(vec![suffix.clone()])
        );
        let selected = prepare(&suffix, offset, &inventory).unwrap();
        assert_eq!(selected.publication, loaded);
        assert_eq!(&CHILD[selected.identity.span().as_range()], "helper");
        let found = references(&selected, &inventory);
        assert!(
            found
                .iter()
                .any(|row| row.publication == suffix && row.span.start() == offset)
        );
        let (_, foreign_child, foreign_region, foreign_caller) = fixture(source);
        assert!(!foreign_region.owns_original_procedure_call(&foreign_caller, call));
        assert!(!region.owns_original_procedure_call(&foreign_caller, call));
        assert!(
            call.declaration_in_region_dependency(&caller, &foreign_child)
                .is_none()
        );
    }

    #[test]
    fn deferred_region_body_call_keeps_debt_and_data_exclusion() {
        super::super::install_surfaces();
        for source in [
            "source child.tcl; proc run {} {opaque; puts [helper]}",
            "source child.tcl; proc run {} {set payload {helper}}",
        ] {
            let (_, child, region, caller) = fixture(source);
            let loaded = OriginalSourceViewPublication::retain(2_u8);
            let suffix = OriginalSourceViewPublication::retain(3_u8);
            let ancestors = [loaded.clone()];
            let inventory = [
                OriginalSourceViewDocument {
                    publication: &loaded,
                    document: OriginalDeclarationDocument {
                        uri: "file:///child.tcl",
                        source: CHILD,
                        analysis: &child,
                    },
                    region: None,
                    ancestors: &[],
                },
                OriginalSourceViewDocument {
                    publication: &suffix,
                    document: OriginalDeclarationDocument {
                        uri: "file:///main.tcl",
                        source,
                        analysis: &caller,
                    },
                    region: Some(&region),
                    ancestors: &ancestors,
                },
            ];
            let offset = u32::try_from(source.rfind("helper").unwrap()).unwrap();
            assert!(prepare(&suffix, offset, &inventory).is_none(), "{source}");
            let changed = source.replace("helper", "other_");
            let stale = [OriginalSourceViewDocument {
                publication: &suffix,
                document: OriginalDeclarationDocument {
                    uri: "file:///main.tcl",
                    source: &changed,
                    analysis: &caller,
                },
                region: Some(&region),
                ancestors: &ancestors,
            }];
            assert!(cursor_publications("file:///main.tcl", offset, &stale).is_none());
        }
    }
}

mod conditional_external_autoload_tests {
    use super::*;
    use tcl_diagnostics::analyser::Analyser;
    use tcl_source_store::SourceStore as _;

    const SOURCE: &str = "source lib/helpers.tcl\n\nproc run {} {\n    puts [greet_helper world]\n    puts [mypkg_autoloaded]\n}\n";
    const CHILD: &str = "proc greet_helper {who} {return \"hi $who\"}\n";
    const PROVIDER: &str = "proc mypkg_autoloaded {} {return 42}\n";

    fn with_views<R>(
        source: &str,
        use_views: impl FnOnce(&[OriginalSourceViewDocument<'_>], &OriginalSourceViewPublication) -> R,
    ) -> R {
        let prefix = Analyser::new().analyse(source, "tcl8.6");
        let load =
            tcl_binding::registry_invocation::source_structure::original_project_source_load_at(
                source, &prefix, 0,
            )
            .unwrap();
        let point = load.source_point_entry(&prefix).unwrap();
        let child = Analyser::new()
            .analyse_with_source_point_entry(CHILD, "tcl8.6", &point)
            .unwrap();
        let regions = load
            .conditional_continuation(&prefix, &child)
            .unwrap()
            .source_regions(&prefix, &child)
            .unwrap();
        assert_eq!(regions.regions().len(), 1);
        let region = &regions.regions()[0];
        let suffix = Analyser::new()
            .analyse_source_region(region, &prefix, &child)
            .unwrap();
        let a = OriginalSourceViewPublication::retain(1_u8);
        let b = OriginalSourceViewPublication::retain(2_u8);
        let c = OriginalSourceViewPublication::retain(3_u8);
        let child_parents = [a.clone()];
        let suffix_parents = [b.clone(), a.clone()];
        let views = [
            OriginalSourceViewDocument {
                publication: &a,
                document: OriginalDeclarationDocument {
                    uri: "file:///main.tcl",
                    source,
                    analysis: &prefix,
                },
                region: None,
                ancestors: &[],
            },
            OriginalSourceViewDocument {
                publication: &b,
                document: OriginalDeclarationDocument {
                    uri: "file:///helpers.tcl",
                    source: CHILD,
                    analysis: &child,
                },
                region: None,
                ancestors: &child_parents,
            },
            OriginalSourceViewDocument {
                publication: &c,
                document: OriginalDeclarationDocument {
                    uri: "file:///main.tcl",
                    source,
                    analysis: &suffix,
                },
                region: Some(region),
                ancestors: &suffix_parents,
            },
        ];
        use_views(&views, &c)
    }

    fn cursor(source: &str) -> u32 {
        u32::try_from(source.rfind("mypkg_autoloaded").unwrap() + 4).unwrap()
    }

    #[test]
    fn deferred_body_index_headers_are_conditional_and_keep_exact_view_owners() {
        use tcl_binding::registry_invocation::source_structure::OriginalNativeDeferredAutoloadObligation as Debt;
        super::super::install_surfaces();
        with_views(SOURCE, |views, suffix| {
            let at = cursor(SOURCE);
            assert!(
                prepare(suffix, at, views).is_none(),
                "new advice must not manufacture ordinary binding"
            );
            let requests = conditional_external_autoload_requests("file:///main.tcl", at, views)
                .expect("canonical deferred source recipe");
            assert_eq!(requests.len(), 1);
            assert_eq!(requests[0].publication(), suffix);
            assert!(requests[0].obligations().contains(&Debt::BodyEntry));
            assert!(requests[0].obligations().contains(&Debt::ActualLookup));
            for debt in [
                Debt::PriorChannelWriteApplicability,
                Debt::PriorChannelWriteNormalContinuation,
                Debt::UnresolvedChannelCallbacks,
                Debt::PostChannelCallbackLookup,
            ] {
                assert!(requests[0].obligations().contains(&debt));
            }
            assert!(
                requests[0]
                    .obligations()
                    .contains(&Debt::UnknownEarlierMutation)
            );
            let store = tcl_source_store::MemoryStore::new();
            store.upsert("/library/impl.tcl", PROVIDER.as_bytes().to_vec());
            let mut resolver = crate::package_resolver_host::PackageResolver::default();
            resolver.add_original_tcl_index("# Tcl autoload index file, version 2.0\nset auto_index(mypkg_autoloaded) [list source [file join $dir impl.tcl]]\n",std::path::Path::new("/library"),&|path|store.is_file(path));
            assert_eq!(
                resolver.resolve_conditional_native_autoload_source(requests[0].advice()),
                [std::path::PathBuf::from("/library/impl.tcl")]
            );
            let provider = Analyser::new().analyse(PROVIDER, "tcl8.6");
            let headers = [OriginalDeclarationDocument {
                uri: "file:///library/impl.tcl",
                source: PROVIDER,
                analysis: &provider,
            }];
            let selected = conditional_external_autoload_header(&requests[0], views, &headers)
                .expect("conditional external source header");
            assert_eq!(selected.request(), &requests[0]);
            assert_eq!(selected.declaration().uri(), headers[0].uri);
            assert_eq!(selected.declaration().span(), Span::new(5, 21));
            assert!(prepare(suffix, at, views).is_none());
        });
    }

    #[test]
    fn deferred_body_index_headers_refuse_stale_foreign_and_ambiguous_providers() {
        super::super::install_surfaces();
        with_views(SOURCE, |views, _| {
            let at = cursor(SOURCE);
            let requests =
                conditional_external_autoload_requests("file:///main.tcl", at, views).unwrap();
            let provider = Analyser::new().analyse(PROVIDER, "tcl8.6");
            let stale = [OriginalDeclarationDocument {
                uri: "file:///library/impl.tcl",
                source: "proc replaced {} {}",
                analysis: &provider,
            }];
            assert!(conditional_external_autoload_header(&requests[0], views, &stale).is_none());
            let duplicate = Analyser::new().analyse(PROVIDER, "tcl8.6");
            let headers = [
                OriginalDeclarationDocument {
                    uri: "file:///library/impl.tcl",
                    source: PROVIDER,
                    analysis: &provider,
                },
                OriginalDeclarationDocument {
                    uri: "file:///other/impl.tcl",
                    source: PROVIDER,
                    analysis: &duplicate,
                },
            ];
            assert!(conditional_external_autoload_header(&requests[0], views, &headers).is_none());
            let caller = views
                .iter()
                .find(|view| view.publication == requests[0].publication())
                .unwrap();
            let foreign = Analyser::new().analyse(SOURCE, "tcl8.6");
            let bad = [OriginalSourceViewDocument {
                publication: caller.publication,
                document: OriginalDeclarationDocument {
                    uri: caller.document.uri,
                    source: SOURCE,
                    analysis: &foreign,
                },
                region: caller.region,
                ancestors: caller.ancestors,
            }];
            assert!(conditional_external_autoload_requests("file:///main.tcl", at, &bad).is_none());
            let changed = format!("{SOURCE} ");
            let bad = [OriginalSourceViewDocument {
                publication: caller.publication,
                document: OriginalDeclarationDocument {
                    uri: caller.document.uri,
                    source: &changed,
                    analysis: caller.document.analysis,
                },
                region: caller.region,
                ancestors: caller.ancestors,
            }];
            assert!(conditional_external_autoload_requests("file:///main.tcl", at, &bad).is_none());
        });
    }

    #[test]
    fn deferred_body_index_headers_preserve_positioned_shadow_and_effect_barriers() {
        super::super::install_surfaces();
        for body in [
            "proc mypkg_autoloaded {} {}; puts [mypkg_autoloaded]",
            "rename mypkg_autoloaded removed; puts [mypkg_autoloaded]",
            "mystery; puts [mypkg_autoloaded]",
            "puts [mystery]; puts [mypkg_autoloaded]",
            "puts [mypkg_autoloaded $arg]",
        ] {
            let source = format!("source lib/helpers.tcl\nproc run {{arg}} {{{body}}}\n");
            with_views(&source, |views, _| {
                assert!(
                    conditional_external_autoload_requests(
                        "file:///main.tcl",
                        cursor(&source),
                        views
                    )
                    .is_none(),
                    "{source}"
                );
            });
        }
    }
    #[test]
    fn deferred_body_index_headers_do_not_omit_an_owning_incomplete_interpretation() {
        super::super::install_surfaces();
        // A real inherited child has body membership, but no ordinary complete
        // root world. It must not vanish when a second interpretation answers.
        let main = "source child.tcl";
        let child_source = "proc run {} {puts [mypkg_autoloaded]}";
        let prefix = Analyser::new().analyse(main, "tcl8.6");
        let load =
            tcl_binding::registry_invocation::source_structure::original_project_source_load_at(
                main, &prefix, 0,
            )
            .unwrap();
        let point = load.source_point_entry(&prefix).unwrap();
        let child = Analyser::new()
            .analyse_with_source_point_entry(child_source, "tcl8.6", &point)
            .unwrap();
        assert!(child.original_completed_command_world().is_none());
        let independent = Analyser::new().analyse(child_source, "tcl8.6");
        let a = OriginalSourceViewPublication::retain(81_u8);
        let b = OriginalSourceViewPublication::retain(82_u8);
        let documents = [
            OriginalSourceViewDocument {
                publication: &a,
                document: OriginalDeclarationDocument {
                    uri: "file:///child.tcl",
                    source: child_source,
                    analysis: &independent,
                },
                region: None,
                ancestors: &[],
            },
            OriginalSourceViewDocument {
                publication: &b,
                document: OriginalDeclarationDocument {
                    uri: "file:///child.tcl",
                    source: child_source,
                    analysis: &child,
                },
                region: None,
                ancestors: &[],
            },
        ];
        let at = cursor(child_source);
        assert!(
            conditional_external_autoload_requests("file:///child.tcl", at, &documents[..1])
                .is_some(),
            "independent positive prerequisite"
        );
        let commands = tcl_binding::registry_invocation::source_structure::source_native_procedure_body_commands(child_source, &child).expect("real inherited body inventory");
        assert!(
            commands.iter().any(|command| command
                .original_words()
                .first()
                .is_some_and(|head| head.span().start() <= at && at < head.span().end())),
            "incomplete owner genuinely claims clicked head"
        );
        assert!(
            conditional_external_autoload_requests("file:///child.tcl", at, &documents).is_none()
        );
    }
}
