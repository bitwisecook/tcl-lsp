import sys,pathlib,tempfile,gen
from gen import T
W={'upl':'uplevel 0 {set t 5}','upl2':'uplevel 0 {\n    set t 5\n  }','eval':'eval {set t 5}','re':'regexp {x(.*)} xab -> t','reupl':'uplevel 0 {regexp {x(.*)} xab -> t}','evre':'eval {regexp {x(.*)} xab -> t}','plain':'set t 5','catch':'catch {set t 5}','upv':'upvar 0 t q; set q 5','ifre':'if 1 {regexp {x(.*)} xab -> t}','lass':'lassign {1 2} t u','caterr':'catch {error e} t','scan':'scan 5 %d t','wh':'foreach t {1 2} {}','app':'append t z','bin':'binary scan ab a t','dw':'dict with d {}','regsub':'regsub a xab b t','gets':'gets $ch t','try':'try {error x} on error t {}'}
for srv in sys.argv[1:]:
  o=[]
  for k,w in W.items():
    t='proc p {d ch} {\n  set t 9\n  %s\n  puts "end $t"\n}\nset ch [open [info script]]\np {t 5} $ch\n'%w;r=pathlib.Path(tempfile.mkdtemp());(r/'m.tcl').write_text(t)
    with T.LspSession(r,pathlib.Path('/home/user/bin/tcl-lsp-server-'+srv),60) as s:
        u=s.open(r/'m.tcl','tcl8.6');q={'line':1,'character':6};x=[a for a in s.request('textDocument/codeAction',{'textDocument':{'uri':u},'range':{'start':q,'end':q},'context':{'diagnostics':[]}}) or [] if a['title'].startswith('Inline variable') and 'disabled' not in a]
        if not x:o.append(k+':-');continue
        a=x[0] if 'edit' in x[0] else s.request('codeAction/resolve',x[0]);z=T.apply_document_edit(t,u,s.encoding,a['edit']);o.append(k+(':ok' if gen.run(t,'8.6')==gen.run(z,'8.6') else ':WRONG'))
  print(srv,o)
