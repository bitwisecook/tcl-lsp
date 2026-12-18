import re,subprocess,sys,time
pid=sys.argv[1]; out=open(sys.argv[2],'w'); n=0
while True:
    try: open(f'/proc/{pid}/stat')
    except FileNotFoundError: break
    r=subprocess.run(['gdb','-p',pid,'-batch','-nx','-ex','set pagination off','-ex','thread apply all bt 250'],capture_output=True,text=True)
    for t in re.split(r"\nThread ", r.stdout):
        fr=[re.sub(r"::h[0-9a-f]{16}$","",f) for f in re.findall(r"^#\d+\s+(?:0x[0-9a-f]+ in )?(\S+?)(?: \(|$)",t,re.M)]
        if any(f.startswith(('tcl_compiler','tcl_lsp','<tcl_')) for f in fr) and not any('park' in f or 'futex_wait' in f or 'epoll' in f for f in fr[:6]):
            out.write(' <- '.join(fr)[:6000]+'\n'); n+=1
    out.flush(); time.sleep(0.1)
print(n,'samples')
