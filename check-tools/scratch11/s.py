import subprocess
H=open('/tmp/steward/run/wcarry/p.py').read().split("H='''")[1].split("'''")[0]
def d(t,b='p5h'):
    open('/tmp/r/y.tcl','w').write(t);o=subprocess.run(['/home/user/bin/tcl-'+b,'diag','--dialect','tcl8.6','/tmp/r/y.tcl'],capture_output=True,text=True).stdout;return 'T1' in o
b='proc p {} {\nset a [gets stdin]\nset b $a\neval $b\n}\np\n'
print('plain',d(b),'with H',d(H+b))
L=H.strip().split('\n')
for l in L:print(d(l+'\n'+b),l)
