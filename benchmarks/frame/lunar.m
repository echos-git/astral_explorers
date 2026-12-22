// T08. Measure the silhouette of a real craft in a full-panel flight view.
#import "../../native/host.m"

static void require(BOOL ok,const char *where){
    if(!ok){fprintf(stderr,"Metal lunar motion failed at %s\n",where);exit(1);}
}

#import "targets.h"

static void *readArray(uint32_t n,size_t stride){
    if(!n)return NULL;
    require(n<=1000000,"fixture size");
    void *data=malloc(n*stride);
    require(data && fread(data,stride,n,stdin)==n,"fixture data");
    return data;
}

static bool readFrame(void *ctx,const Input *input,Packet *out,const float *adv){
    *out=*(const Packet*)ctx;
    return fread(out->scene,sizeof(out->scene),1,stdin)==1;
}

int main(int argc,char **argv){
    @autoreleasepool {
        require(argc==2,"shader argument");
        NSString *code=[NSString stringWithContentsOfFile:@(argv[1]) encoding:NSUTF8StringEncoding error:NULL];
        id<MTLDevice> dev=MTLCreateSystemDefaultDevice();
        require(code && dev,"shader and device");
        uint32_t n[3];
        require(fread(n,sizeof(n),1,stdin)==1,"fixture header");
        Packet p={.revision=1,.modelCount=n[0],.activeCount=n[1],.indexCount=n[1],.flexCount=n[2]};
        p.model=readArray(n[0],sizeof(*p.model));
        p.indices=readArray(n[1],sizeof(*p.indices));
        p.flex=readArray(n[2],sizeof(*p.flex));
        require(p.model && p.indices && n[1]%3==0 && n[2]<=128,"draw counts");
        for(uint32_t i=0;i<n[1];i++)require(p.indices[i]<n[0],"index range");
        Renderer *r=[Renderer new];
        NSUInteger samples=[dev supportsTextureSampleCount:4]?4:1;
        require([r setup:dev shader:code cb:readFrame host:&p samples:samples],"renderer setup");
        r->input.w=PanelWidth/2.;r->input.h=PanelHeight/2.;
        MTLRenderPassDescriptor *pass=passFor(r,PanelWidth,PanelHeight);
        id<MTLTexture> depth=pass.depthAttachment.resolveTexture?:pass.depthAttachment.texture;
        size_t pixels=PanelWidth*PanelHeight;
        float *z=malloc(pixels*sizeof(float));
        bool *mask=malloc(pixels*sizeof(bool));
        require(z && mask,"readback allocation");
        double reference=0;
        for(int frame=0;frame<3;frame++){
            require([r render:pass drawable:nil queued:NULL],"draw");
            [depth getBytes:z bytesPerRow:PanelWidth*sizeof(*z)
                fromRegion:MTLRegionMake2D(0,0,PanelWidth,PanelHeight) mipmapLevel:0];
            size_t changed=0,covered=0;
            double center=0;
            for(size_t i=0;i<pixels;i++){
                require(z[i]>=0 && z[i]<=1,"valid depth");
                bool occupied=z[i]>0;
                if(!frame)mask[i]=occupied;
                changed+=occupied!=mask[i];
                if(occupied){covered++;center+=i/PanelWidth;}
            }
            require(covered>10000 && covered<pixels/2,"visible foreground");
            center/=covered;
            if(!frame)reference=center;
            double jump=fabs(center-reference);
            fprintf(stderr,"%lux MSAA, view %d: %zu hull pixels, %zu changed, %.3f px vertical drift\n",
                samples,frame,covered,changed,jump);
            if(frame==1)require(!changed,"shared motion");
            if(frame==2)require(changed>100 && jump>10,"early f32 control");
        }
        free(z);free(mask);
        free((void*)p.model);free((void*)p.indices);free((void*)p.flex);
    }
    return 0;
}
