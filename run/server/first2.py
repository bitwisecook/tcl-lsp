# first edit 4 s after opening, then one a second: how long do hover and completion wait? peak memory of the server
import sys,os,time
sys.argv,A=[sys.argv[0],sys.argv[1],'0'],sys.argv
exec(open('/tmp/steward-t0.py').read().split('random.seed')[0])
def hwm(p):return round(int([l for l in open(f'/proc/{p}/status') if l.startswith('VmHWM')][0].split()[1])/1e6,1)
q=A[2];DL=[0.5,10,25,50]
for b in A[3:]:
  for dl in DL:
    s=lsp.S(b,D);p=s.p.pid;s.open(q,T[q]);time.sleep(dl);W=[];T0=time.time()
    for i in range(20):
        s.change(q,T[q]+'\n#'+'x'*(i+1));w=[]
        for n in ('textDocument/hover','textDocument/completion'):
            t0=time.time();s.rq(n,{'textDocument':{'uri':s.u(q)},'position':{'line':40,'character':6}},150);w.append(round(time.time()-t0,1))
        W.append(max(w));time.sleep(1)
    print(b,'delay',dl,'first',W[0],'later max',max(W[1:]),'over 1 s',sum(x>1 for x in W),'wall',round(time.time()-T0),'peak GB',hwm(p),flush=True);s.p.kill()
