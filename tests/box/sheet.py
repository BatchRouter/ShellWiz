#!/usr/bin/python3 -I
"""sheet.py OUT IN... : puts pictures in two columns"""
import sys
from PIL import Image
ims=[Image.open(f).convert('RGB') for f in sys.argv[2:]]
w,h=960,int(960*ims[0].height/ims[0].width)
o=Image.new('RGB',(w*2+10,(h+10)*((len(ims)+1)//2)))
for i,m in enumerate(ims): o.paste(m.resize((w,h)),((i%2)*(w+10),(i//2)*(h+10)))
o.save(sys.argv[1])
