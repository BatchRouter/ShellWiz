# The box sometimes settles on a small screen; every picture uses the same size.
for i in 1 2 3 4; do xrandr -s 1440x900; sleep .6; xrandr | grep -q "current 1440 x 900" && break; done; sleep .6
# Someone at another computer, who would be cut off without a network.
export SSH_CONNECTION="192.0.2.1 50000 192.0.2.2 22"
