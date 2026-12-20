import sys
R=[".......11.......", ".......22.......", "...1111111111...", "..122222222221..",
"..123333333321..", ".1123433334321.1", ".1123433334321.1", "..123333333321..",
"..123335533321..", "..122222222221..", "...1111111111...", "....12222221....",
"..112222222211..", ".12212222221221.", ".11.12222221.11.", ".....111111....."]
C={'1':'#17140F','2':'#F3EFE4','3':'#8AD5EA','4':'#17140F','5':'#E5683B'}
bg=sys.argv[1]; out=sys.argv[2]
S=1024; px=36; off=(S-16*px)//2
o=[f'<svg xmlns="http://www.w3.org/2000/svg" width="{S}" height="{S}" shape-rendering="crispEdges">',
 f'<rect x="64" y="64" width="896" height="896" rx="200" fill="{bg}"/>']
for j,row in enumerate(R):
  for i,ch in enumerate(row):
    if ch!='.': o.append(f'<rect x="{off+i*px}" y="{off+j*px+16}" width="{px}" height="{px}" fill="{C[ch]}"/>')
o.append('</svg>'); open(out,'w').write('\n'.join(o))
