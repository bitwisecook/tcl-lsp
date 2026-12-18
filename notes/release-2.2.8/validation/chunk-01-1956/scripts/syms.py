import sys,os,json
sys.path.insert(0,'/home/user/audit/notes/release-2.2.8/validation/chunk-01-1956/scripts'); sys.path.insert(0,'/home/user/tcl-lsp/.claude/skills/lsp-client')
import lspq, lsp_client as L
K='/tmp/claude-0/s/252694261972/scratchpad/keep'
for f in sys.argv[1:]:
  for b in ('base','fixed'):
    c=L.LspClient(lspq.mkroot(),[f'{K}/{b}-3078/tcl-lsp-server']); c.start(); L.initialize(c); c.wait_for_workspace_scan(60)
    r=lspq.process(c,os.path.abspath(f),False,60); c.process.kill()
    print(os.path.basename(f),b,'classes',[s[1] for s in r['symbols'] if s[2]==5],'diag',[(d[0]+1,d[2]) for d in r['diag']])
