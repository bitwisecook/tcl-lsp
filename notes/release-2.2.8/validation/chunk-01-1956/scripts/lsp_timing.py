import sys,os,time,resource,json
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__))); sys.path.insert(0,'/home/user/tcl-lsp/.claude/skills/lsp-client')
import lspq, lsp_client as L
K='/tmp/claude-0/s/252694261972/scratchpad/keep'
f=os.path.abspath(sys.argv[1]); pos=sys.argv[2]
for b in ('base','fixed'):
    r0=resource.getrusage(resource.RUSAGE_CHILDREN)
    c=L.LspClient(lspq.mkroot(),[f'{K}/{b}-3078/tcl-lsp-server']); c.start(); L.initialize(c); c.wait_for_workspace_scan(60)
    t=time.time(); uri,_=L.open_document(c,f)
    p=c.wait_for_diagnostics(uri,600,first=True); t1=time.time()-t
    time.sleep(3); n=len(c.diagnostic_publications(uri))
    ln,cc=map(int,pos.split(':'))
    t=time.time(); c.send_request('textDocument/definition',{'textDocument':{'uri':uri},'position':{'line':ln,'character':cc}},timeout=600); td=time.time()-t
    t=time.time(); c.send_request('textDocument/references',{'textDocument':{'uri':uri},'position':{'line':ln,'character':cc},'context':{'includeDeclaration':True}},timeout=600); tr=time.time()-t
    t=time.time(); c.send_request('textDocument/documentSymbol',{'textDocument':{'uri':uri}},timeout=600); ts=time.time()-t
    c.process.kill(); c.process.wait()
    r1=resource.getrusage(resource.RUSAGE_CHILDREN)
    print(os.path.basename(f),b,'first-diag %.1fs'%t1,'pubs',n,'def %.2fs refs %.2fs docsym %.2fs'%(td,tr,ts),'server cpu %.1fs'%(r1.ru_utime+r1.ru_stime-r0.ru_utime-r0.ru_stime),flush=True)
