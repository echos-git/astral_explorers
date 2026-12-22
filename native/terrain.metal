// Approximate the shadow by projecting the stack axis onto the tangent
// plane. The soft edge broadens with distance from the receiving surface.
inline float stackShadow(float2 point,float3 eye,float3 sun,float altitude,constant float* s){
    float ambient=.61f*glow(point,float2(4.79f,3.5f))*(1.f-smoothstep(1.f,31.f,altitude));
    if(sun.y<=0.f||altitude>=124.f)return ambient;
    float3 tip=eye+float3(s[56],s[57],s[58]);
    float3 base=tip-s[42]*float3(s[62],s[63],s[64]);
    float2 slope=sun.xz/max(.099f,sun.y);
    float2 start=base.xz-slope*(base.y+altitude);
    float2 delta=tip.xz-slope*(tip.y+altitude)-start;
    float along=saturate(dot(point-start,delta)/max(.001f,dot(delta,delta)));
    float radius=1.38f-.91f*smoothstep(.79f,1.f,along);
    float penumbra=.17f+.047f*abs(altitude+mix(base.y,tip.y,along));
    float dark=band(length(point-start-along*delta),radius,penumbra);
    return max(ambient,dark*.549f*smoothstep(0.f,.13f,sun.y)*(1.f-smoothstep(.7f,124.f,altitude)));
}

// Reuse the sky pass's mipmapped noise volume for fine surface grain.
// Body-fixed 3D samples avoid a stretched projection at the poles.
inline float3 detail(float3 soil,float3 fixed,float aa,bool lunar,texture3d<float> noise){
    constexpr sampler ss(coord::normalized,filter::linear,mip_filter::linear,address::repeat);
    float lod=log2(max(.001f,aa)*float(noise.get_width()));
    float2 broad=noise.sample(ss,fixed/618.f,level(lod-9.27f)).rg;
    float2 fine=noise.sample(ss,fixed/38.f,level(lod-5.25f)).rg;
    float variation=dot(broad-.5f,float2(.6f,.32f))+dot(fine-.5f,float2(.46f,.3f));
    soil+=(lunar?float3(.22f):float3(.31f,.215f,.11f))*variation;
    if(aa<1.f)soil+=.19f*(noise.sample(ss,fixed/2.7f,level(lod-1.43f)).g-.5f);
    if(aa<.2f)soil+=.09f*(noise.sample(ss,fixed/.91f,level(lod+.14f)).r-.5f);
    if(!lunar && fixed.y>0.f){
        float2 p=fixed.xz;
        // The concrete apron is centered at the rotating launch site.
        float d=length(p);
        if(d<1300.f){
            float2 joints=abs(fract(p/5.1f+.5f)-.5f)*5.1f;
            float3 apron=float3(.277f,.309f,.32f)+.052f*(noise2(p*1.07f)-.5f);
            apron*=1.f-.31f*band(min(joints.x,joints.y),.048f,aa);
            apron=mix(apron,float3(.887f,.604f,.151f),.81f*band(d-10.67f,.19f,aa));
            float road=band(p.x,3.88f,aa)*span1(p.y,-49.f,1287.f,aa);
            float crossway=band(p.y+49.f,3.88f,aa);
            float lines=band(abs(p.y+49.f)-3.28f,.099f,aa);
            lines=max(lines,band(p.y+49.f,.094f,aa)*band(repeat1(p.x,5.4f),1.44f,aa));
            apron=mix(apron,float3(.8f,.798f,.747f),.71f*lines);
            soil=mix(soil,apron,max(max(band(d,13.7f,aa),road),crossway));
        }
    }
    return soil;
}

// Positions and normals arrive in camera space, +Z forward.
struct GroundVertex {
    packed_float3 view, normal;
    float material, moisture;
};
struct GroundRaster {
    float4 position [[position]];
    float3 view, normal;
    float2 land;
    float2 uv;
};

vertex GroundRaster terrainVertex(uint vid [[vertex_id]],uint tile [[instance_id]],
                                   device const GroundVertex *vertices [[buffer(0)]],
                                   constant float *s [[buffer(2)]]) {
    GroundVertex src=vertices[81*tile+vid];
    float3 v=src.view;
    float3 lens=readAxis(s,s[2]>1.5f?16:32);
    float2 size=float2(s[0],s[1]);
    float2 center=lens.xy/size*float2(2,-2)+float2(-1,1);
    float4 clip=float4(center*v.z+v.xy*(2*lens.z)/size,.1f,v.z);
    return {clip,v,src.normal,float2(src.material,src.moisture),clip.xy*float2(.5f,-.5f)+.5f*v.z};
}

fragment float4 terrainFragment(GroundRaster in [[stage_in]],constant float *s [[buffer(0)]],
                                 texture2d<float> sky [[texture(0)]],texture2d<float> clouds [[texture(1)]],
                                 texture3d<float> noise [[texture(2)]]){
    bool lunar=in.land.y<0.f;
    bool map=s[2]>1.5f;
    bool primary=!map && lunar==(s[10]>.5f);
    float3x3 basis=map?chartBasis(s):float3x3(readAxis(s,26),readAxis(s,29),readAxis(s,23));
    float3 delta=basis*in.view;
    float distance=length(delta);
    float3 ray=delta/distance;
    float3 sun=map?chartSun():readAxis(s,39);
    float3 normal=normalize(basis*in.normal);
    float3 vale=map?readAxis(s,8):(s[10]>.5f?readAxis(s,35):-float3(s[20],s[21]+s[8]+s[9],s[22]));
    float lit=dot(normal,sun);
    float value=in.land.x;
    float3 soil;
    if(lunar){
        soil=float3(.464f,.472f,.498f)*(.45f+value);
    }else{
        float3 sea=mix(float3(.023f,.103f,.221f),float3(.077f,.389f,.458f),smoothstep(-350.f,0.f,value));
        float glint=pow(saturate(dot(reflect(ray,normal),sun)),96.f);
        sea+=float3(.64f,.64f,.55f)*glint*saturate(3.f*lit);
        float3 land=mix(float3(.598f,.505f,.31f),float3(.151f,.323f,.181f),smoothstep(.12f,.62f,in.land.y));
        land=mix(land,float3(.422f,.392f,.346f),smoothstep(450.f,1250.f,value));
        float coast=max(1.f,fwidth(value));
        float beach=1.f-smoothstep(0.f,31.f,value);
        land=mix(land,float3(.73f,.66f,.47f),beach*saturate(34.f/coast));
        soil=mix(sea,land,saturate(.5f+value/coast));
        float3 radial=normalize((map?in.view:delta)-vale);
        float latitude=abs((map?basis:flightBasis(s))*radial).z;
        float ice=max(smoothstep(.928f,.98f,latitude+.032f*(in.land.y-.5f)),smoothstep(1330.f,1650.f,value));
        soil=mix(soil,float3(.86f,.9f,.95f),ice);
    }
    float aa=max(length(dfdx(delta)),length(dfdy(delta)));
    if(primary){
        float3 eye=readAxis(s,20);
        if(aa<100.f&&(lunar||value>0.f)){
            float3 p=eye+delta+float3(0,s[9]+s[8],0);
            float2 spin=lunar?float2(s[54],s[55]):float2(s[52],s[53]);
            soil=detail(soil,bodyAxes(flightBasis(s)*p,spin),aa,lunar,noise);
        }
        // Leave the deck and its recessed exhaust trench to the vehicle mesh.
        if(!lunar && length(readAxis(s,71)+eye)<260.f && length(delta-readAxis(s,71))<4.99f)discard_fragment();
        if(s[13]<124.f)soil*=1.f-stackShadow(eye.xz+delta.xz,eye,sun,s[13],s);
    }
    if(lunar){
        // Soft fill keeps relief legible on the dark side during approach.
        float fill=1.f-smoothstep(1000.f,45000.f,distance);
        float slope=dot(normal,normalize(float3(-.7f,.54f,.45f)));
        soil*=.32f+.93f*saturate(lit)+fill*(.27f+.27f*slope);
    }else{
        soil*=.22f+.95f*sqrt(saturate(lit));
    }
    if(!lunar||length(vale)<distance){
        SkyLight air=sampleSky(in.uv/in.view.z,sky,clouds,distance);
        soil=throughAir(soil,air);
    }
    return float4(soil,1);
}
