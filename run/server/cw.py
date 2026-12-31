import sys,os,resource,subprocess,time,tempfile
sys.path.insert(0,'/tmp/steward-sets/run/wlsp');import lsp
b=sys.argv[1];d=tempfile.mkdtemp(prefix='steward-cw-');o=subprocess.Popen
def P(*a,**k):return o(*a,preexec_fn=lambda:resource.setrlimit(resource.RLIMIT_AS,(6<<30,6<<30)),**k)
subprocess.Popen=P
for n,(t,c) in {'else':('if {$a} {puts 1} else{puts 2; puts 3} ',None),'x':('x{;}',None),'ok':('if {$a} {puts 1} else {puts 2; puts 3} ',None),'xin':('x{a;b} ',None),'q':('puts a"b;c ',None)}.items():
    open(d+'/a.tcl','w').write(t);s=lsp.S(b,d);s.open('a.tcl',t);s.settle('a.tcl',10);t0=time.time()
    e=s.rq('textDocument/completion',{'textDocument':{'uri':s.u('a.tcl')},'position':lsp.pos(t,len(t))},15)
    time.sleep(.3);print(b,n,round(time.time()-t0,1),'DEAD' if s.dead or (isinstance(e,dict) and 'dead' in e) else 'TIMEOUT' if isinstance(e,dict) and 'timeout' in e else 'answer',s.p.poll(),flush=True)
    s.p.kill();s.p.wait()
