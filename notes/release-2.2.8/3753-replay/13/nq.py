import sys,pathlib,tempfile
sys.path.insert(0,'/mnt/project-files/chunk-13/edits'); import qlib,tcl_probe as T
sys.path.insert(0,'/mnt/project-files/chunk-13/replay/rust-63039a618b')
import issues
for srv in ('227','r10'):
  root=pathlib.Path(tempfile.mkdtemp())
  with T.LspSession(root,pathlib.Path('/tmp/bin/lsp-'+srv),60) as s:
    for k,t in [x for x in qlib.P.items() if x[0].startswith('i3705')]:
      f=root/(k+'.tcl'); f.write_text(t); uri=s.open(f,'tcl8.6'); ds=qlib.diags(s,uri)
      for d in ds:
        for a in qlib.actions(s,uri,d['range'],[d]):
          if 'noqa' in a['title']:
            g=T.apply_document_edit(t,uri,s.encoding,a['edit']); f2=root/(k+'_after.tcl'); f2.write_text(g); u2=s.open(f2,'tcl8.6')
            print(srv,k,a['title'][:20],'before',d['range']['start'],[x['code'] for x in ds],'after',[(x['code'],x['range']['start']) for x in qlib.diags(s,u2)]); print('   '+g.replace('\n','\n   '))
