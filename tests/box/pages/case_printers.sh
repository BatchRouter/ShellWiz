search printers; sleep 1.5; shot 1
at 674 202 1.5; at 374 282 .8; at 376 362 2; shot 9     # options: print on both sides
at 674 202 1                                # close them again
at 897 311 1.5                              # make the second printer default
at 890 247 1.5                              # cancel the waiting document
at 289 202 1.5; shot 2                      # pause the first
at 556 306 1; shot 3                        # remove asks first
at 290 345 1.5; shot 4                      # confirmed, and refused
at 330 434 1.5; shot 5                      # search
at 927 454 1; shot 6                        # name form
at 305 564 2; at 426 209 1.5; shot 7        # added, then a test page
touch $T/print-down; sleep 6; shot 8        # service gone
