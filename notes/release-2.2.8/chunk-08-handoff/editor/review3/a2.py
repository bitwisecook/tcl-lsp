from a1 import *
for diag in (False,True):
  for gap in (0.05,0.3):
    os.system('rm -rf %s/*'%W)
    open(W+'/here.tcl','w').write('proc helper {} {return 1}\nputs [helper]\n')
    open(W+'/peer.tcl','w').write('puts [helper]\n')
    for i in range(60): open(W+'/f%d.tcl'%i,'w').write(''.join('proc f%d_%d {a b} {if {$a} {puts $b}; return [expr {$a+%d}]}\n'%(i,j,j) for j in range(60)))
    c=session({'features':{'diagnostics':diag}}); u='file://'+W+'/here.tcl'; p='file://'+W+'/peer.tcl'
    a='proc helper {} {return 1}\nputs [helper]\n'; b='set longer 1; '+a
    c.open(u,a); time.sleep(0.3)
    t0=time.time(); i=ren(c,u,a,'helper',wait=False); time.sleep(gap); c.change(u,b,2)
    r=c.wait(i,100); print('diag',diag,'gap',gap,'took',round(time.time()-t0,2))
    if isinstance(r,dict):
        print('  edits',[(e['range']['start'],e['range']['end']['character']) for e in r['changes'].get(u,[])]); show(r,{u:b}); show(r,{u:a}); show(r,{p:'puts [helper]\n'})
    else: print(r)
    # prepareRename before scan from consumer
    c.p.kill()
    c=session({'features':{'diagnostics':diag}}); c.open(p,'puts [helper]\n'); time.sleep(.2)
    print('  prepare from consumer during scan:',c.req('textDocument/prepareRename',dict(textDocument=dict(uri=p),position=dict(line=0,character=8)))); c.p.kill()
