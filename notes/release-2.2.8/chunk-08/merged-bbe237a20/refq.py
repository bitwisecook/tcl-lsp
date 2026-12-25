import sys,time,collections
s=open('edm.py').read(); i=s.index("glob={"); srv=sys.argv[1]; exec(s[:i]); N=int(sys.argv[2])
exec(s[s.index("pack={"):s.index("for op in (['a.tcl','b.tcl'],['a.tcl']):")])
rf={'a.tcl':'namespace eval ::pkg { proc helper {} {} }\n','b.tcl':'source a.tcl\nputs [::pkg::helper]\n'}
for name,fs,ex in (('pack',pk,pack),):
  for op in (['a.tcl','b.tcl'],['b.tcl','a.tcl'],['a.tcl']):
    for delay in (0,.1,.2,.4):
      c=collections.Counter()
      for _ in range(N):
        w=W(fs,op,ex); time.sleep(delay); r=w.ask('references','a.tcl',fs['a.tcl'].index('helper'),context={'includeDeclaration':True}); w.end(); c[' '.join(sorted(x['uri'].rsplit('/',1)[1] for x in r['result'] or []))]+=1
      print(name,op,delay,dict(c))
