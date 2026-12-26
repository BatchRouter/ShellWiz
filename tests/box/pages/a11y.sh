# The accessibility bus of the box, on its own session bus and never the real
# one. Source it before the program starts.
/usr/libexec/at-spi-bus-launcher --launch-immediately --a11y=1 --screen-reader=1 \
    >"$T/a11y.log" 2>&1 &
export NO_AT_BRIDGE=0
sleep 1.5
