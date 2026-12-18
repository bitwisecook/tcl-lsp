import sys,os,json,time
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__))); sys.path.insert(0,'/home/user/tcl-lsp/.claude/skills/lsp-client')
import lspq, lsp_client as L
K='/tmp/claude-0/s/252694261972/scratchpad/keep'
LG=json.load(open(os.path.join(os.path.dirname(os.path.abspath(__file__)),'..','raw','legend-fixed.json')))
L.SEMANTIC_TOKEN_TYPES=LG['tokenTypes']; L.SEMANTIC_TOKEN_MODIFIERS=LG['tokenModifiers']
names=sys.argv[2:]; reps=int(sys.argv[1])
for n in names:
    f=os.path.abspath(f'fixtures/p2/{n}/f.tcl'); src=open(f).read()
    for b in ('base','fixed'):
        outs=[]
        for i in range(reps):
            cl=L.LspClient(lspq.mkroot(),[f'{K}/{b}-3078/tcl-lsp-server']); cl.start(); L.initialize(cl); cl.wait_for_workspace_scan(60)
            r=lspq.process(cl,f,False,60); cl.process.kill()
            toks=L.decode_semantic_tokens(r['semtok'],src)
            outs.append(tuple((t['line'],t['col'],t['text'],t['type']) for t in toks if t['text'] in ('m','m2','mxm','bm')))
        print(n,b,'stable' if len(set(outs))==1 else 'UNSTABLE',outs[0] if len(set(outs))==1 else outs)
