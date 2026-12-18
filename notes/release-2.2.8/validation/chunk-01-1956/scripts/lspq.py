#!/usr/bin/env python3
"""One LSP session per (binary,file): settled diagnostics, documentSymbol, semantic tokens,
and definition/references/hover at every word token. 0-based positions in output.
usage: lspq.py BIN FILE [--nav] [--timeout S]  -> JSON on stdout"""
import sys, os, re, json, time
sys.path.insert(0, '/home/user/tcl-lsp/.claude/skills/lsp-client')
import lsp_client as L

DIALECT=os.environ.get('LSPQ_DIALECT','tcl8.6')
def configure(c): pass
def mkroot():
    import tempfile
    r=tempfile.mkdtemp(prefix='lspq-root-',dir='/tmp/claude-0/s/252694261972/scratchpad')
    open(os.path.join(r,'.tcl-lsp.ini'),'w').write('[project]\ndialect = %s\n'%DIALECT)
    return r

def flat(syms, out, depth=0):
    for s in syms or []:
        r = s.get('selectionRange') or s.get('range') or s.get('location', {}).get('range')
        out.append([depth, s['name'], s.get('kind'), s.get('detail'), r['start']['line'] if r else None, r['start']['character'] if r else None])
        flat(s.get('children'), out, depth+1)

def loc(x):
    if not x: return []
    if isinstance(x, dict): x=[x]
    return sorted([[l.get('uri','')[-40:].split('/')[-1], l['range']['start']['line'], l['range']['start']['character']] for l in x if 'range' in l])

def process(c, path, nav, tmo, poslist=None):
    res = {}
    t0=time.time()
    if True:
        uri, text = L.open_document(c, path)
        # settle: wait until publications stop changing for 1.5s
        last=None; stable=0; end=time.time()+tmo
        while time.time()<end:
            pubs=c.diagnostic_publications(uri)
            n=len(pubs)
            if n and n==last:
                stable+=1
                if stable>=8: break
            else: stable=0
            last=n; time.sleep(0.2)
        p=c.wait_for_diagnostics(uri, 1)
        res['diag']=sorted([[d['range']['start']['line'],d['range']['start']['character'],str(d.get('code')),d.get('severity'),d['message']] for d in (p or {}).get('diagnostics',[])])
        res['npub']=len(c.diagnostic_publications(uri))
        r=c.send_request('textDocument/documentSymbol',{'textDocument':{'uri':uri}}, timeout=tmo)
        o=[]; flat(r,o); res['symbols']=o
        try:
            st=c.send_request('textDocument/semanticTokens/full',{'textDocument':{'uri':uri}}, timeout=tmo)
            res['semtok']=(st or {}).get('data',[])
        except Exception as e: res['semtok_err']=str(e)
        if poslist:
            nv={}
            for pp in poslist:
                ln,cc=map(int,pp.split(':'))
                pr={'textDocument':{'uri':uri},'position':{'line':ln,'character':cc}}
                d=loc(c.send_request('textDocument/definition',pr,timeout=300))
                rf=loc(c.send_request('textDocument/references',{**pr,'context':{'includeDeclaration':True}},timeout=300))
                nv[pp]=[d,rf]
            res['pos']=nv
        if nav:
            nv={}
            lines=text.split('\n')
            for ln,line in enumerate(lines):
                for m in re.finditer(r'[A-Za-z_:][\w:]*', line):
                    col=m.start()
                    # position inside word: use start; also for ::qualified use the last segment start
                    pos=[col]
                    if '::' in m.group(0): pos.append(m.start()+m.group(0).rfind('::')+2)
                    for cc in pos:
                        k=f'{ln}:{cc}'
                        pr={'textDocument':{'uri':uri},'position':{'line':ln,'character':cc}}
                        try:
                            d=loc(c.send_request('textDocument/definition',pr,timeout=20))
                            rf=loc(c.send_request('textDocument/references',{**pr,'context':{'includeDeclaration':True}},timeout=20))
                            h=c.send_request('textDocument/hover',pr,timeout=20)
                            hv=None
                            if h:
                                ct=h.get('contents'); hv=ct.get('value') if isinstance(ct,dict) else json.dumps(ct)
                                hv=hv[:200]
                            if d or rf or hv: nv[k]=[m.group(0),d,rf,hv]
                        except Exception as e: nv[k]=[m.group(0),'ERR '+str(e)]
            res['nav']=nv
    res['wall']=round(time.time()-t0,2)
    c.send_notification('textDocument/didClose',{'textDocument':{'uri':uri}})
    return res

def main():
    binp, path = sys.argv[1], os.path.abspath(sys.argv[2])
    nav = '--nav' in sys.argv
    tmo = 60
    if '--timeout' in sys.argv: tmo = float(sys.argv[sys.argv.index('--timeout')+1])
    poslist = sys.argv[sys.argv.index('--pos')+1].split(',') if '--pos' in sys.argv else None
    rt=os.path.dirname(path)
    c = L.LspClient(rt, [binp]); t0=time.time(); c.start()
    res = {}
    try:
        L.initialize(c); configure(c)
        scan=None
        try: scan=c.wait_for_workspace_scan(150)[:120]
        except Exception as e: scan='TIMEOUT '+str(e)[:80]
        res = process(c, path, nav, tmo, poslist); res['scan']=scan
    finally:
        res['total_wall']=round(time.time()-t0,2)
        try: c.shutdown()
        except Exception: pass
        try: c.process.kill()
        except Exception: pass
    json.dump(res, sys.stdout)
if __name__=='__main__': main()
