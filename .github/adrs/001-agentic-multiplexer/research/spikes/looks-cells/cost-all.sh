#!/bin/sh
# Leave them uncovered: Ghostty draws nothing in a window that is fully covered.
c none idle 8 FX_CALM=1; c px idle 8 FX_CALM=1; c px idle 8; c px idle 8 FX_LOOP_MS=100; c px idle 8 FX_LOOP_MS=200
c px idle 8 FX_CALM=1 FX_PANES=22; c px idle 8 FX_PANES=22
c px live 10 FX_CALM=1; c px live 10 FX_CALM=1 FX_HZ=60; c px live 10 FX_CALM=1 FX_HZ=20; c px live 10 FX_PANES=22
c px storm 10; c px storm 10 FX_PANES=22; c cells live 10; c cells storm 10; c cells storm 10 FX_PANES=22
