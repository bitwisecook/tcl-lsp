import re,ast,collections
t=open('/home/user/out/check-5a72e7c3d3/own-w210-8.6-w210-b3442.txt').read()
for kind in('raises','runs'):
    l=re.search(r'vs b3442 '+kind+r' LOST (\d+) \{.*?\} (\[.*?\]) NEW (\d+) \{.*?\} (\[.*?\])',t);print(kind,l.groups())
