import sys,os,re
sys.path.insert(0,'/tmp/steward-sets/run/wlsp');import lsp
H='oo::class create C {\n    variable «n»\n    constructor {} {set n 1}\n    method go {} {incr n; return $n}\n}\n'
U={'global':'set n G\nputs [[C new] go]$n\n','global_after':'puts [[C new] go]\nset n G\nputs $n\n','noread':'set n G\nputs [[C new] go]\n','proc':'proc f {} {set n 3; return $n}\nputs [f][[C new] go]\n','procg':'set n G\nproc f {} {global n; return $n}\nputs [f][[C new] go]\n','ns':'namespace eval q {variable n 5}\nputs [[C new] go]\n','foreach':'foreach n {1 2} {puts $n}\nputs [[C new] go]\n','for':'for {set n 0} {$n < 2} {incr n} {puts [[C new] go]}\n','noobj':'set n G\nputs $n\n','other':'oo::class create D {variable n; constructor {} {set n 5}; method x {} {return $n}}\nputs [[D new] x][[C new] go]\n','q':'set n 4\nset o [C new]\nputs [$o go]\nputs "$n"\n'}
for b in sys.argv[1:]:
    r='/tmp/steward-g/'+b;os.makedirs(r,exist_ok=True);s=lsp.S(b,r,{'dialect':'tcl8.6'})
    for k,u in U.items():
        t=H+u;o=t.index('«');t=t.replace('«','').replace('»','');f=k+'.tcl';s.open(f,t);s.settle(f)
        e=s.rq('textDocument/rename',{'textDocument':{'uri':s.u(f)},'position':lsp.pos(t,o),'newName':'fresh'})
        print(b,k,'REFUSED '+str(e.get('error',e))[:230] if not e or 'error' in e else 'ok');s.nt('textDocument/didClose',{'textDocument':{'uri':s.u(f)}})
    s.close()
