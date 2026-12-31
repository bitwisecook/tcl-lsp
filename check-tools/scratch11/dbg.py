import json,subprocess,re
for j,t,w in json.load(open('/tmp/r/rd2.json')):
    sd,v,d,k,ln=j;f=f'{d}/{k}.tcl';g=lambda b:[l.split(':')[1] for l in subprocess.run([f'/home/user/bin/tcl-{b}','diag','--enable','W210','--dialect','tcl'+v,f],capture_output=True,text=True).stdout.split('\n') if ' W210 ' in l]
    L=open(f).read().split('\n');n=re.search(r'#(\d+)$',L[int(ln)-1])[1]
    r=[re.findall(rf'(BAD|OK) {n}\b',subprocess.run(['tclsh'+v,f'{d}/{k}.run',c],capture_output=True,text=True).stderr) for c in '01']
    print(sd,k,ln,'7',ln in g('p7h'),'9',ln in g('p9e'),r,'|',L[int(ln)-1],'|',subprocess.run(['tclsh'+v],input='puts [info complete [read [open {%s}]]]'%f,capture_output=True,text=True).stdout.strip())
