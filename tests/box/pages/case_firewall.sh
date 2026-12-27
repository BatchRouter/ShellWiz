scroll(){ python3 -I $T/scroll.py $((WX+600)) $((WY+400)) $1; }
search firewall; sleep 1.5; scroll 30; at 297 ${MORE:-619} 1; scroll 30; shot 6; at 336 548 1.5
