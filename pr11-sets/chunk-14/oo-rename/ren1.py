import sys,pathlib; sys.path.insert(0,'/home/user/tcl-lsp/.claude/skills/tcl-probe'); import tcl_probe as T
f=pathlib.Path(sys.argv[2]); l,c=map(int,sys.argv[3].split(':'))
with T.LspSession(f.parent,pathlib.Path(sys.argv[1]),60) as s:
    x=T.op_rename(s,s.open(f,'tcl8.6'),{'line0':l-1,'col0':c-1},'zfreshq'); print(x.get('error') or sorted((e['file'].split('/')[-1],e['line0']+1,e['col0']+1) for e in x['locations']))
