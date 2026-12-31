import sys,os,pathlib,tempfile
sys.path.insert(0,'/mnt/project-files/chunk-13/edits'); import qlib,tcl_probe as T
t=pathlib.Path('/tmp/v/dg.irul').read_text()
root=pathlib.Path(tempfile.mkdtemp())
with T.LspSession(root,pathlib.Path('/tmp/bin/lsp-r10'),60) as s:
  for lang,ext in(('tcl-irule','irul'),('f5-irules','irul'),('tcl8.6','tcl')):
    f=root/('a_%s.%s'%(lang,ext)); f.write_text(t); uri=s.open(f,lang); ds=qlib.diags(s,uri)
    got=set()
    for i in range(len(t)):
        for a in qlib.actions(s,uri,{'start':qlib.pos(t,i),'end':qlib.pos(t,i)},ds): got.add(a['title'])
    print(lang,[g for g in got if 'data-group' in g])
  t='set n 5; set m "a \\\n b[string length $n]"; puts [expr {$n + 1}]$m\n'
  f=root/'n.tcl'; f.write_text(t); uri=s.open(f,'tcl8.6'); ds=qlib.diags(s,uri); print([d.get('code') for d in ds])
  for d in ds:
    for a in qlib.actions(s,uri,d['range'],[d]):
      if 'noqa' in a['title']:
        g=T.apply_document_edit(t,uri,s.encoding,a['edit']); f2=root/'n2.tcl'; f2.write_text(g); u2=s.open(f2,'tcl8.6'); print(repr(g),[x.get('code') for x in qlib.diags(s,u2)])
