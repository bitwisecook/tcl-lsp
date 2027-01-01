"""inject.py LIB.RS : LOCAL THROW-AWAY additions for #2546 (never commit): a test that drops a pack reload while its write waits, and commands that panic in a handler / inside a write"""
import sys,re
p=sys.argv[1];s=open(p).read();new='fn run_to_the_end' in s or 'db.write(' in s
bw="""
            "boom.write" => {
                let held = self.db.lock().await;
                %s
                Ok(None)
            }""" % ("self.db.write(held, |_| panic!(\"boom in a write\")).await;" if new else "let mut held = held; let _x: &mut tcl_lsp_db::TclDatabase = &mut held; panic!(\"boom in a write\");\n                #[allow(unreachable_code)]")
a='        match params.command.as_str() {\n            "tcl-lsp.minifyDocument"'
assert s.count(a)==1
s=s.replace(a,a.replace('\n            "tcl-lsp','\n            "boom.handler" => panic!("boom in a handler"),'+bw+'\n            "tcl-lsp',1))
t='''
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn zz_dropped_reload() {
        for hold in [true, false] {
        let dir = std::env::temp_dir().join(format!("zzdrop{}{hold}", std::process::id()));
        std::fs::create_dir_all(dir.join(".tcl-lsp")).unwrap();
        let pack = |n: u32| std::fs::write(dir.join(".tcl-lsp/extensions.tclspec"), format!("speclib churn 1.0 {{\\n\\ncommand churnnoop{n} {{\\n    dialects tcl8.6+\\n    arity 1\\n}}\\n\\n}}\\n")).unwrap();
        pack(0);
        let backend = test_backend();
        *backend.workspace_folders.lock().await = vec![Uri::from_file_path(&dir).unwrap()];
        backend.reload_spec_packs(ReloadTrigger::RebuildIndex).await;
        let uri = Uri::from_file_path(dir.join("a.tcl")).unwrap();
        let text = "churnnoop0 1\\nchurnnoop1 1\\n";
        backend.did_open(DidOpenTextDocumentParams { text_document: tower_lsp_server::ls_types::TextDocumentItem { uri: uri.clone(), language_id: "tcl".to_owned(), version: 1, text: text.to_owned() } }).await;
        *backend.workspace_scan_persist_index.lock().await = Some(Arc::new(std::sync::atomic::AtomicBool::new(true)));
        backend.scan_workspace(false).await;
        let show = async |what: &str| {
            crate::rt::sleep(std::time::Duration::from_secs(3)).await;
            let d = backend.full_diagnostics_for(&uri, Arc::from(text), "tcl9.0".to_owned(), "tcl").await;
            let m: Vec<String> = d.iter().filter(|d| d.message.contains("Unknown command")).map(|d| d.message.chars().take(30).collect()).collect();
            let ix = { let docs = backend.documents.lock("zz").await; docs.get(&uri).unwrap().indexed_revision == DocumentState::NOT_INDEXED };
            println!("ZZ hold={hold} {what}: unknown={m:?} inputs_epoch={} not_indexed={ix}", backend.diag_inputs_epoch());
        };
        show("start, pack 0").await;
        pack(1);
        let reader = backend.db.snapshot("held-zz").await;
        let rel = std::thread::spawn(move || { std::thread::sleep(std::time::Duration::from_millis(1500)); drop(reader); });
        let h = crate::rt::spawn({ let backend = backend.clone(); async move { let _ = backend.rebuild_workspace_index().await; } });
        if hold {
            for _ in 0..1400 { if backend.db.try_lock().is_err() { break; } crate::rt::sleep(std::time::Duration::from_millis(1)).await; }
            println!("ZZ write waits: {}", backend.db.try_lock().is_err());
            h.abort();
            println!("ZZ dropped: {}", h.await.is_err());
        } else { h.await.unwrap(); }
        rel.join().unwrap();
        show("after the reload").await;
        let c = backend.reload_spec_packs(ReloadTrigger::RebuildIndex).await;
        show(&format!("second reload changed={c}")).await;
        backend.reschedule_all_open_documents().await;
        show("all documents rescheduled").await;
        let e = tcl_registry::overlay_epoch();
        let stale = tcl_lsp_db::set_overlay_epoch(&mut *backend.db.lock().await, e);
        println!("ZZ hold={hold} overlay epoch was stale: {stale}");
        }
    }

    /// Wait until a write holds the database'''
m='    /// A cancelled pair of Salsa enrichment reads\n'
assert s.count(m)==1
t=t.rsplit('\n\n    /// Wait until',1)[0]
s=s.replace(m,t.lstrip('\n')+'\n\n'+m)
open(p,'w').write(s)
