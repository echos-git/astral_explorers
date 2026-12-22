#include <metal_stdlib>
using namespace metal;
struct Raster { float4 p [[position]]; float2 uv; float4 color; };
struct Shape { packed_float2 p; uint color; };
struct Letter { packed_float2 p; packed_float2 uv; uint color; };
float4 decodeColor(uint c) {return float4((c>>24)&255,(c>>16)&255,(c>>8)&255,c&255)/255.f;}
vertex Raster bgVertex(uint vid [[vertex_id]]) {
    float2 uv=float2((vid<<1)&2,vid&2);
    return {float4(uv*float2(2,-2)+float2(-1,1),0,1),uv,float4(1)};
}
fragment float4 bgFragment(Raster in [[stage_in]], constant float* s [[buffer(0)]]) {
    return float4(scenery(in.uv*float2(s[0],s[1]),s),1);
}
vertex Raster shapeVertex(uint vid [[vertex_id]],constant float2 &size [[buffer(1)]],device const Shape *shapes [[buffer(0)]]){
    Shape v=shapes[vid];
    return {float4(float2(v.p)/size*float2(2,-2)+float2(-1,1),0,1),float2(0),decodeColor(v.color)};
}
vertex Raster fontVertex(uint vid [[vertex_id]],constant float2 &size [[buffer(1)]],device const Letter *letters [[buffer(0)]]){
    Letter v=letters[vid];
    return {float4(float2(v.p)/size*float2(2,-2)+float2(-1,1),0,1),float2(v.uv),decodeColor(v.color)};
}
fragment float4 shapeFragment(Raster in [[stage_in]]){return in.color;}
fragment float4 fontFragment(Raster in [[stage_in]],texture2d<float> font [[texture(0)]]){
    constexpr sampler ss(coord::normalized,filter::linear,address::clamp_to_edge);
    return float4(in.color.rgb,in.color.a*font.sample(ss,in.uv).r);
}

// Positions are model-local metres. Both camera and craft translations are
// rebased before conversion to float on the CPU.
struct HullVertex { packed_float3 pos, normal; uint color, part; };
struct HullRaster {
    float4 position [[position]];
    float3 normal;
    float3 eye;
    float4 color;
    float2 light; // emissive flag, selection amount
};
float3 readAxis(constant float* s, uint i) {return float3(s[i],s[i+1],s[i+2]);}
inline float3 rotateFin(float3 v,float3 axis,float sn,float cs) {
    return v*cs+cross(axis,v)*sn+axis*(dot(axis,v)*(1.f-cs));
}
vertex HullRaster vehicleVertex(uint vid [[vertex_id]], device const HullVertex *vertices [[buffer(0)]],
                                constant float *s [[buffer(2)]]) {
    HullVertex v=vertices[vid];
    float3 p=v.pos, n=v.normal;
    bool flame=(v.part & 0x80000000u)!=0u;
    bool deck=v.part==0x40000000u;
    // The four Atlas hinges run radially through a common point on the
    // vehicle axis. The baked mesh already includes the engine's twist.
    if(s[2]==1.f && (v.part & (1u<<27))!=0u) {
        uint station=(v.part>>25)&3u;
        float azimuth=s[18]+M_PI_F*(.25f+.5f*float(station));
        float3 axis=float3(sin(azimuth),0.f,cos(azimuth));
        float3 pivot=float3(0.f,1.05f-s[19],0.f);
        float angle=s[14+station],sn=sin(angle),cs=cos(angle);
        p=pivot+rotateFin(p-pivot,axis,sn,cs);
        n=rotateFin(n,axis,sn,cs);
    }
    if(flame) {
        float flicker=1.f+.052f*sin(75.f*s[7])+.038f*sin(125.f*s[7]);
        // Flame vertices store the local exit depth of their own nozzle
        // in the unused normal. Side stacks needn't end at the same height.
        p.y=(p.y+n.x)*flicker*sqrt(s[68])-n.x;
    }
    float3x3 axes=float3x3(readAxis(s,59),readAxis(s,62),readAxis(s,65));
    float3 delta=deck ? readAxis(s,71)+p : readAxis(s,56)+axes*p;
    float3 normal=deck ? n : axes*n;
    float depth=dot(delta,readAxis(s,23));
    float2 xy=float2(dot(delta,readAxis(s,26)),dot(delta,readAxis(s,29)));
    float2 size=float2(s[0],s[1]);
    float2 center=float2(s[32],s[33])/size*float2(2,-2)+float2(-1,1);
    float4 clip=float4(center*depth+xy*(2*s[34])/size,depth-.1f,depth);
    uint part=v.part & ~0x0e000000u;
    float selectAmount=(float(part)==s[11]) ? .56f :
                       (float(part)==s[69]) ? .42f : (float(part)==s[70] ? .18f : 0.f);
    return {clip,normal,-delta,decodeColor(v.color),float2(flame?1.f:0.f,selectAmount)};
}
fragment float4 vehicleFragment(HullRaster in [[stage_in]],constant float* s [[buffer(0)]]) {
    if(in.light.x>.5f)return in.color;
    float3 n=normalize(in.normal),v=normalize(in.eye);
    float3 sun=readAxis(s,39);
    float diffuse=saturate(dot(n,sun));
    float hemi=.5f+.5f*n.y;
    float3 ambient=mix(float3(.19f,.18f,.18f),float3(.39f,.47f,.59f),hemi);
    float3 bounce=float3(.31f,.4f,.53f)*saturate(dot(n,float3(.85f,.15f,-.5f)));
    float3 lighting=ambient+bounce+float3(.83f,.77f,.68f)*diffuse;
    float highlight=pow(saturate(dot(n,normalize(sun+v))),42.f);
    float edge=pow(1.f-saturate(abs(dot(v,n))),3.f);
    float3 c=in.color.rgb*lighting+.34f*highlight+float3(.15f,.22f,.33f)*edge;
    float3 tint=s[11]>=0.f ? float3(.44f,1.f,.66f) : float3(1.f,.66f,.13f);
    c=mix(c,tint,saturate(in.light.y*(1.f+.95f*edge)));
    return float4(c,in.color.a);
}

vertex Raster navVertex(uint id [[vertex_id]], constant float *s [[buffer(2)]]) {
    float2 uv=float2(id&1u,id>>1u)*2.f-1.f;
    float2 pixel=float2(s[80],s[81])+uv*float2(1,-1)*s[82];
    float2 xy=pixel/float2(s[0],s[1])*float2(2,-2)+float2(-1,1);
    return {float4(xy,0,1),uv,float4(1)};
}
fragment float4 navFragment(Raster in [[stage_in]],constant float *s [[buffer(0)]]) {
    if(dot(in.uv,in.uv)>1.f)discard_fragment();
    return float4(navball(in.uv,s),1.f);
}

