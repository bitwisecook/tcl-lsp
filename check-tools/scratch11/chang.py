import sys,pathlib,tempfile,resource
resource.setrlimit(resource.RLIMIT_AS,(5<<30,5<<30))
sys.path.insert(0,'/home/user/tcl-lsp/.claude/skills/tcl-probe');import tcl_probe as T
def hang(t,p,b,m='completion'):
    d=pathlib.Path(tempfile.mkdtemp());f=d/'c.tcl';f.write_text('');s=T.LspSession(d,pathlib.Path('/home/user/bin/tcl-lsp-server-'+b),60);s.__enter__()
    s.client.send_notification('textDocument/didOpen',{'textDocument':{'uri':f.as_uri(),'languageId':'tcl8.6','version':1,'text':t}});l=t.count('\n',0,p);c=p-(t.rfind('\n',0,p)+1)
    try:s.client.send_request('textDocument/'+m,{'textDocument':{'uri':f.as_uri()},'position':{'line':l,'character':c}},timeout=3);return False
    except TimeoutError:return True
    except RuntimeError:return False
    finally:s.client.process.kill()
t='set l [lmaing repe"[at $;i 2}]\n'
def best(t):
    ch=True
    while ch:
        ch=False
        for i in range(len(t)):
            u=t[:i]+t[i+1:]
            if any(hang(u,p,'p10fe') for p in {len(u.rstrip('\n')),}):t=u;ch=True;break
    return t
r=best(t);print(repr(r),{b:hang(r,len(r.rstrip('\n')),b) for b in('v227','rust','p10z','p10fe')})
