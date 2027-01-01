"""replay.py DIFF.json SERVER... : the file of a storm's difference alone: opened as it is at the end, and edited step by step as in the storm; which E codes does it get?"""
import sys,os,json
D=json.load(open(sys.argv[1]));SR=sys.argv[2:];here=os.path.dirname(os.path.abspath(__file__));code=open(here+'/storm.py').read().split("for f in F[:N]:OPEN.add(f)")[0]
for srv in SR:
    os.environ.update(FILES='1',END='compare');sys.argv=['x',srv,'1','0'];g={'__file__':here+'/storm.py','__name__':'x'};exec(code,g);s=g['s'];W=g['W'];g['stop'][0]=1;PK=g['PK'];PK.unlink(missing_ok=True)
    def diag(u):
        r=s.req('textDocument/diagnostic',{'textDocument':{'uri':u}});return sorted((d['code'],d['range']['start']['line'],d['range']['start']['character']) for d in r['result']['items'] if d['code'][0]=='E')
    def opn(u,t):s.note('textDocument/didOpen',{'textDocument':{'uri':u,'languageId':'tcl','version':1,'text':t}})
    clo=lambda u:s.note('textDocument/didClose',{'textDocument':{'uri':u}})
    for k in range(3):u=(W/f'a{k}/x.tcl').as_uri();opn(u,D['text']);print(os.path.basename(srv),'opened at the end',diag(u));clo(u)
    for wait in(0,1):
        u=(W/f'h{wait}/x.tcl').as_uri();opn(u,D['history'][0])
        for i,ch in enumerate(D['history'][1:]):
            s.note('textDocument/didChange',{'textDocument':{'uri':u,'version':i+2},'contentChanges':ch})
            if wait:e=diag(u)
        print(os.path.basename(srv),'edited','with' if wait else 'without','a question after each edit',diag(u));clo(u)
    for dl in('tcl8.4','tcl8.5','tcl8.6','tcl9.0','tcl9.1'):
        s.cmd('setSessionDialectOverride',dl);u=(W/f'{dl}/x.tcl').as_uri();opn(u,D['text']);print('  ',dl,diag(u));clo(u)
    s.p.kill()
