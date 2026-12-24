import sys,os,time,threading,json
sys.path.insert(0,'/home/user/tcl-lsp/.claude/skills/lsp-client')
import lsp_client as C
from pathlib import Path
BIN=os.environ.get('BIN','/home/user/tcl-lsp/target/debug/tcl-lsp-server')
def start(root):
    c=C.LspClient(str(root),[BIN]); lk(c); c.start(); C.initialize(c); return c
def openf(c,uri,text,v=1,lang='tcl'):
    c.send_notification('textDocument/didOpen',{'textDocument':{'uri':uri,'languageId':lang,'version':v,'text':text}})
def change(c,uri,text,v):
    c.send_notification('textDocument/didChange',{'textDocument':{'uri':uri,'version':v},'contentChanges':[{'text':text}]})
def rename(c,uri,l,ch,n,t=60):
    try: r=c.send_request('textDocument/rename',{'textDocument':{'uri':uri},'position':{'line':l,'character':ch},'newName':n},timeout=t)
    except Exception as e: return repr(e)
    return {k.split('/')[-1]:len(v) for k,v in ((r or {}).get('changes') or {}).items()} if r else r
def lk(c):
    L=threading.RLock(); o=c._send
    def s(d,timeout=30.0):
        with L: return o(d,timeout=timeout)
    c._send=s
