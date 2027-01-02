rm -rf out$1; mkdir out$1
for f in /tmp/sh/*; do
 { echo '#version 300 es'; echo 'precision highp float; precision highp int; precision highp sampler2D; precision highp sampler2DArray; precision highp sampler2DArrayShadow; precision highp samplerCube; precision highp usampler2D; precision highp sampler3D;'
 if [ $1 = 1 ]; then sed 's/^#version.*//' $f; else sed -E 's/^#version.*//; /^#extension/d; s/\bnoperspective //; s/^uniform (u?)samplerBuffer/uniform \1sampler2D/; s/sampler1D/sampler2D/g' $f; fi; } > out$1/${f##*/}; done
