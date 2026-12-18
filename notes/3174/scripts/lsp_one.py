import sys,os,time,tempfile
sys.path.insert(0,"/home/user/tcl-lsp/.claude/skills/lsp-client")
import lsp_client as L
b,path=sys.argv[1],sys.argv[2]
root=tempfile.mkdtemp(prefix="lsp1-",dir="/tmp/claude-0/s/013768028653/scratchpad")
c=L.LspClient(root,["taskset","-c","2",f"{b}/tcl-lsp-server"]); c.start(); L.initialize(c); c.wait_for_workspace_scan(120)
t=time.monotonic(); uri,_=L.open_document(c,path)
p=c.wait_for_diagnostics(uri,900,first=True); print("first diag",round(time.monotonic()-t,1),"alive",c.process.poll() is None,flush=True)
s=c.send_request("textDocument/documentSymbol",{"textDocument":{"uri":uri}},timeout=900)
k={}
def w(xs):
    for x in xs or []:
        k[x.get("kind")]=k.get(x.get("kind"),0)+1; w(x.get("children"))
w(s); print("classes",k.get(5,0),"methods",k.get(6,0),"alive",c.process.poll() is None)
print("\n".join(c.get_stderr_lines()[-15:]))
c.process.kill()
