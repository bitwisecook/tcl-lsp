# p.py bins...: objects before and after an iRule (or a property) with unusual marks and braces must be found by query, validate, grep, redact, split+merge, tmsh
import subprocess,sys,itertools,collections
R={'plain':'  pool /Common/p1','cmt1':'  # a " here','cmt2':'  # a " here\n  # and " there " x','str':'  set x "a b"','esc':'  set x "a\\"b"','lone_esc':'  set x a\\"b','rgx':'  if { [regexp {"} [HTTP::uri]] } { log local0. hi }','rgx2':'  set y [string map {" x} $z]','apos':"  # don't",'cb_q':'  set x "a}b"\n  if { 1 } { }','ob_q':'  set x "a{b}"','cb_ob':'  set x "}{"','ob_c':'  # { }','esc_b':'  set x \\{\n  set y \\}','html':'  HTTP::respond 200 content "<a href=\\"x\\">{ }</a>"','semi':'  set x 1 ;# "q','mid':'  set x a"b','multi':'  set x "line1\n  line2 { }\n  "','crl':'  # a " here\r','sw':'  switch [HTTP::uri] {\n    "/a\\"" { pool /Common/p1 }\n    default { }\n  }','three':'  set a """','look':'  # "\n  # }  {\n','ltm':'  # ltm pool /Common/fake { }','ltmq':'  set t "\nltm pool /Common/fake { }\n"'}
def rule(n,b):return f'ltm rule /Common/{n} {{\nwhen HTTP_REQUEST {{\n{b}\n}}\n}}\n'
SEC='auth user shop {\n    encrypted-password hidden-value\n    description "a } b { c"\n}\n'
MON='ltm monitor http /Common/m1 {\n    defaults-from /Common/http\n    recv "}\\" x"\n    send "GET / HTTP/1.1\\r\\nHost: \\"a\\"\\r\\n"\n}\n'
DG='ltm data-group internal /Common/dg {\n    records {\n        "a \\" b" { data "{" }\n        "c}" { }\n    }\n    type string\n}\n'
def pool(n):return f'ltm pool /Common/{n} {{ }}\n'
VS='ltm virtual /Common/v {\n    destination /Common/192.0.2.1:80\n    pool /Common/p1\n    rules { /Common/a }\n}\n'
def run(b,a,t):
    r=subprocess.run(['../../bin/f5-'+b]+a,input=t.encode(),capture_output=True,timeout=60);return r.stdout.decode()
C={}
for (k,x) in R.items():
    C[k+'.first']=rule('a',x)+pool('p1')+VS+SEC+MON+DG+pool('p2')
    C[k+'.last']=pool('p1')+VS+SEC+MON+DG+pool('p2')+rule('a',x)
    for k2 in('cmt1','plain','cb_q'):C[f'{k}.{k2}']=rule('a',x)+pool('p1')+VS+rule('b',R[k2])+SEC+MON+DG+rule('c',x)+pool('p2')
B=sys.argv[1:];S=collections.defaultdict(list);O={}
for b in B:
    for k,t in C.items():
        o={}
        for q in('pool','virtual','rule','monitor'):o[q]=run(b,['query','--raw',f'.ltm.{q}[].name','-'],t).split()
        o['val']=run(b,['validate','-'],t);o['red']=run(b,['redact','-'],t);o['stats']=run(b,['stats','-'],t);O[b,k]=o
        bad=[]
        if o['pool']!=['p1','p2']:bad.append('pool')
        if o['virtual']!=['v']:bad.append('virtual')
        nr=t.count('ltm rule /');
        if len(o['rule'])!=nr:bad.append('rule')
        if o['val'].count('empty-pool')!=2:bad.append('validate')
        if 'hidden-value' in o['red']:bad.append('SECRET')
        if bad:S[b].append((k,bad))
    print(b,len(C),'wrong',len(S[b]),S[b][:40])
if len(B)>1:
    a,b=B[:2];g=[k for k in C if not any(k==x for x,_ in S[a]) and not any(k==x for x,_ in S[b])]
    print('good in both',len(g),'but different:',[(k,[q for q in O[a,k] if O[a,k][q]!=O[b,k][q]]) for k in g if O[a,k]!=O[b,k]][:12])
