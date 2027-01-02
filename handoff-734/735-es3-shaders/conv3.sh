bash conv.sh 2; rm -rf out3; cp -r out2 out3
perl -0pi -e 's/texelFetch\((bones),\s*(.+?),\s*0\)/texelFetch($1, ivec2($2, 0), 0)/g; s/texelFetch\((uCluster\w+),\s*((?:[^()]|\([^()]*\))+)\)/texelFetch($1, ivec2(($2) % 1024, ($2) \/ 1024), 0)/g; s/samplerCubeArray/samplerCube/g; s/textureLod\(prefilter, vec4\(R, float\(index\)\), mipLevel\)/textureLod(prefilter, R, mipLevel)/g' out3/*
