// AppKit and Metal lifetime boundary. GPU buffers are owned by the renderer
// and recycled only after their command buffer's completion handler fires.
#import <Cocoa/Cocoa.h>
#import <MetalKit/MetalKit.h>
#import <CoreText/CoreText.h>
#import <ImageIO/ImageIO.h>
#include <stdbool.h>
#include <stdint.h>

typedef struct {
    float w,h,dt,x,y,scroll;
    bool down,pressed,released,rightDown,rightPressed,releaseControl;
    uint8_t keys[256],hits[256];
} Input;
typedef struct {
    uint32_t first,count;
    float pose[12];
} DebrisDraw;
typedef struct {
    const void *shapes; size_t shapeCount;
    const void *letters; size_t letterCount;
    float scene[84];
    const void *model;
    const uint32_t *indices;
    size_t modelCount,indexCount,activeCount;
    uint64_t revision;
    const DebrisDraw *debris;
    size_t debrisCount;
    const void *terrain; size_t patchCount;
} Packet;
_Static_assert(sizeof(Input)==544 && offsetof(Input,keys)==30 && sizeof(Packet)==448 && offsetof(Packet,terrain)==432 && offsetof(Packet,model)==368, "Rust bridge layout mismatch");
_Static_assert(offsetof(Packet,debris)==416 && sizeof(DebrisDraw)==56 && offsetof(DebrisDraw,pose)==8, "Debris layout mismatch");
typedef bool (*Callback)(void*,Input const*,Packet*,const float*);

@interface GameView: MTKView
@property(nonatomic,assign) Input *controls;
@end
enum { OptionPeriod = 134 }; // Input.hits index shared with platform.rs.
static unsigned keyIndex(NSEvent *e){
    switch(e.keyCode){
        case 123:return 128; case 124:return 129; case 126:return 130; case 125:return 131;
        case 51:return 8; case 117:return 127;case 36:case 76:return 13;case 53:return 27;
    }
    NSString *s=e.charactersIgnoringModifiers;
    if(!s.length)return 0;
    unsigned ch=[s characterAtIndex:0];
    if(ch>='a' && ch<='z')ch-=32;
    return ch<128?ch:0;
}
@implementation GameView
-(BOOL)acceptsFirstResponder{return YES;}
-(void)keyDown:(NSEvent*)e{unsigned k=keyIndex(e); if(!k||!_controls)return;
    if(!_controls->keys[k]){
        _controls->hits[k]=1;
        // The modifier can be released before the next render callback.
        if(k=='.')_controls->hits[OptionPeriod]=(e.modifierFlags&NSEventModifierFlagOption)!=0;
    }
    _controls->keys[k]=1;}
-(void)keyUp:(NSEvent*)e{if(_controls)_controls->keys[keyIndex(e)]=0;}
-(void)flagsChanged:(NSEvent*)e{
    if(!_controls)return;
    _controls->keys[132]=(e.modifierFlags&NSEventModifierFlagShift)!=0;
    _controls->keys[133]=(e.modifierFlags&NSEventModifierFlagControl)!=0;
}
-(void)mouseDown:(NSEvent*)e{
    if(!_controls)return;
    NSPoint mouse=[self convertPoint:e.locationInWindow fromView:nil];
    _controls->x=mouse.x;_controls->y=self.bounds.size.height-mouse.y;
    _controls->down=true;_controls->pressed=true;
}
-(void)mouseUp:(NSEvent*)e{
    if(!_controls)return;
    _controls->down=false;
    _controls->released=true;
    // flagsChanged: may run again before the next render callback.
    _controls->releaseControl=(e.modifierFlags&NSEventModifierFlagControl)!=0;
}
-(void)rightMouseDown:(NSEvent*)e{if(_controls){_controls->rightDown=true;_controls->rightPressed=true;}}
-(void)rightMouseUp:(NSEvent*)e{if(_controls)_controls->rightDown=false;}
-(void)scrollWheel:(NSEvent*)e{if(_controls)_controls->scroll+=e.scrollingDeltaY*(e.hasPreciseScrollingDeltas?0.12:1.);}
@end

static id<MTLTexture> buildFont(id<MTLDevice> device,float *advances){
    const size_t w=1024,h=1728;
    CGColorSpaceRef space=CGColorSpaceCreateDeviceGray();
    CGContextRef ctx=CGBitmapContextCreate(NULL,w,h,8,w,space,kCGImageAlphaNone);
    CGColorSpaceRelease(space);
    if(!ctx)return nil;
    CGContextSetGrayFillColor(ctx,1,1);
    CGContextSetShouldAntialias(ctx,true);
    CGContextSetShouldSmoothFonts(ctx,false);
    NSArray *fonts=@[[NSFont systemFontOfSize:48 weight:NSFontWeightMedium],
                     [NSFont systemFontOfSize:48 weight:NSFontWeightBold],
                     [NSFont monospacedSystemFontOfSize:48 weight:NSFontWeightSemibold]];
    for(int f=0;f<3;f++){
        CTFontRef font=(__bridge CTFontRef)fonts[f];
        for(UniChar c=32;c<127;c++){
            unsigned i=f*128+c;
            CGGlyph glyph;
            if(!CTFontGetGlyphsForCharacters(font,&c,&glyph,1))continue;
            advances[i]=(float)CTFontGetAdvancesForGlyphs(font,kCTFontOrientationHorizontal,&glyph,NULL,1);
            CGPoint origin=CGPointMake((i%16)*64+6,h-((i/16)*72+6+CTFontGetAscent(font)));
            CTFontDrawGlyphs(font,&glyph,&origin,1,ctx);
        }
    }
    MTLTextureDescriptor *d=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatR8Unorm width:w height:h mipmapped:NO];
    d.storageMode=MTLStorageModeShared;
    d.usage=MTLTextureUsageShaderRead;
    id<MTLTexture> tex=[device newTextureWithDescriptor:d];
    [tex replaceRegion:MTLRegionMake2D(0,0,w,h) mipmapLevel:0 withBytes:CGBitmapContextGetData(ctx) bytesPerRow:w];
    CGContextRelease(ctx);
    return tex;
}

static id<MTLTexture> skyTexture(id<MTLDevice> device,MTLPixelFormat format,NSUInteger w,NSUInteger h){
    MTLTextureDescriptor *d=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format width:w height:h mipmapped:NO];
    d.storageMode=MTLStorageModePrivate;
    d.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
    return [device newTextureWithDescriptor:d];
}

static id<MTLComputePipelineState> computePipeline(id<MTLDevice> device,id<MTLLibrary> library,NSString *name){
    id<MTLFunction> fn=[library newFunctionWithName:name];
    NSError *err=nil;
    id<MTLComputePipelineState> state=fn?[device newComputePipelineStateWithFunction:fn error:&err]:nil;
    if(!state)NSLog(@"Metal kernel %@ failed: %@",name,err);
    return state;
}

@interface Renderer : NSObject <MTKViewDelegate, NSWindowDelegate, NSApplicationDelegate> {
@public Input input;
    float _adv[384];
    id<MTLDevice> _device;
    id<MTLCommandQueue> _queue;
    id<MTLRenderPipelineState> _pipelines[6];
    id<MTLBuffer> _grid;
    id<MTLComputePipelineState> _sky;
    id<MTLTexture> _air, _noise, _skyView, _cloudTransmission;
    id<MTLDepthStencilState> _depth, _background;
    id<MTLBuffer> _model, _indices;
    uint64_t _revision;
    id<MTLTexture> _atlas;
    id<MTLBuffer> _buffers[3];
    dispatch_semaphore_t _slots[3];
    int _next;
    NSUInteger _samples;
    CFTimeInterval _last;
    Callback _callback;
    void *_context;
    BOOL _drawing;
}
@property(nonatomic,assign) BOOL failed;
-(BOOL)setup:(id<MTLDevice>)device shader:(NSString*)code cb:(Callback)cb host:(void*)host samples:(NSUInteger)samples;
-(BOOL)capture:(NSString*)path width:(NSUInteger)w height:(NSUInteger)h;
@end
@implementation Renderer
-(BOOL)setup:(id<MTLDevice>)device shader:(NSString*)code cb:(Callback)cb host:(void*)host samples:(NSUInteger)samples{
    _context=host;_callback=cb;_device=device;_samples=samples;
    _queue=[device newCommandQueue];
    NSError *err=nil;
    id<MTLLibrary> library=[device newLibraryWithSource:code options:nil error:&err];
    if(!library){NSLog(@"Metal shader error: %@",err);return NO;}
    id<MTLComputePipelineState> bake=computePipeline(device,library,@"bakeAir");
    id<MTLComputePipelineState> clouds=computePipeline(device,library,@"bakeClouds");
    _sky=computePipeline(device,library,@"skyView");
    _air=skyTexture(device,MTLPixelFormatR16Float,256,128);
    MTLTextureDescriptor *volume=[MTLTextureDescriptor new];
    volume.textureType=MTLTextureType3D;
    volume.pixelFormat=MTLPixelFormatRG8Unorm;
    volume.width=volume.height=volume.depth=96;
    volume.mipmapLevelCount=7;
    volume.storageMode=MTLStorageModePrivate;
    volume.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
    _noise=[device newTextureWithDescriptor:volume];
    if(!bake||!clouds||!_sky||!_air||!_noise)return NO;
    // Bake once on the same queue as the draws. Metal tracks the dependency.
    id<MTLCommandBuffer> init=[_queue commandBuffer];
    id<MTLComputeCommandEncoder> enc=[init computeCommandEncoder];
    if(!enc)return NO;
    [enc setComputePipelineState:bake];
    [enc setTexture:_air atIndex:0];
    [enc dispatchThreads:MTLSizeMake(_air.width,_air.height,1) threadsPerThreadgroup:MTLSizeMake(8,8,1)];
    [enc setComputePipelineState:clouds];
    [enc setTexture:_noise atIndex:0];
    [enc dispatchThreads:MTLSizeMake(_noise.width,_noise.height,_noise.depth) threadsPerThreadgroup:MTLSizeMake(4,4,4)];
    [enc endEncoding];
    id<MTLBlitCommandEncoder> mips=[init blitCommandEncoder];
    if(!mips)return NO;
    [mips generateMipmapsForTexture:_noise];
    [mips endEncoding];
    [init commit];
    // One 9 x 9 vertex grid per instance, shared by both bodies and every LOD.
    uint16_t grid[8*8*6];
    for(int y=0;y<8;y++)for(int x=0;x<8;x++){
        int i=(y*8+x)*6, a=y*9+x;
        grid[i]=a;grid[i+1]=a+1;grid[i+2]=a+10;
        grid[i+3]=a;grid[i+4]=a+10;grid[i+5]=a+9;
    }
    _grid=[device newBufferWithBytes:grid length:sizeof(grid) options:MTLResourceStorageModeShared];
    if(!_grid)return NO;
    NSArray *prefix=@[@"bg",@"shape",@"font",@"vehicle",@"nav",@"terrain"];
    for(NSUInteger j=0;j<prefix.count;j++){
        MTLRenderPipelineDescriptor *pd=[MTLRenderPipelineDescriptor new];
        pd.vertexFunction=[library newFunctionWithName:[prefix[j] stringByAppendingString:@"Vertex"]];
        pd.fragmentFunction=[library newFunctionWithName:[prefix[j] stringByAppendingString:@"Fragment"]];
        pd.rasterSampleCount=_samples;
        pd.depthAttachmentPixelFormat=MTLPixelFormatDepth32Float;
        MTLRenderPipelineColorAttachmentDescriptor *color=pd.colorAttachments[0];
        color.pixelFormat=MTLPixelFormatBGRA8Unorm;
        color.blendingEnabled=j!=0 && j!=5;
        color.sourceRGBBlendFactor=MTLBlendFactorSourceAlpha;
        color.destinationRGBBlendFactor=MTLBlendFactorOneMinusSourceAlpha;
        color.sourceAlphaBlendFactor=MTLBlendFactorOne;
        color.destinationAlphaBlendFactor=MTLBlendFactorOneMinusSourceAlpha;
        _pipelines[j]=[device newRenderPipelineStateWithDescriptor:pd error:&err];
        if(!_pipelines[j]){NSLog(@"Metal pipeline error: %@",err);return NO;}
        if(j<3)_slots[j]=dispatch_semaphore_create(1);
    }
    MTLDepthStencilDescriptor *depth=[MTLDepthStencilDescriptor new];
    depth.depthCompareFunction=MTLCompareFunctionGreater;
    depth.depthWriteEnabled=YES;
    _depth=[device newDepthStencilStateWithDescriptor:depth];
    depth.depthCompareFunction=MTLCompareFunctionEqual;
    depth.depthWriteEnabled=NO;
    _background=[device newDepthStencilStateWithDescriptor:depth];
    _atlas=buildFont(device,_adv);
    return _atlas && _queue && _depth && _background;
}
// Only the smooth atmospheric field is filtered. Planet silhouettes, surface
// detail, stars, the vehicle and the UI still use the full drawable.
-(BOOL)encodeSky:(id<MTLCommandBuffer>)cmd target:(id<MTLTexture>)target packet:(const Packet*)p {
    double scale=MIN(.5,1152./MAX(target.width,target.height));
    NSUInteger w=ceil(target.width*scale),h=ceil(target.height*scale);
    if(_skyView.width!=w||_skyView.height!=h){
        _skyView=skyTexture(_device,MTLPixelFormatRGBA16Float,w,h);
        _cloudTransmission=skyTexture(_device,MTLPixelFormatR8Unorm,w,h);
        if(!_skyView||!_cloudTransmission)return NO;
    }
    id<MTLComputeCommandEncoder> enc=[cmd computeCommandEncoder];
    if(!enc)return NO;
    [enc setComputePipelineState:_sky];
    [enc setBytes:p->scene length:sizeof(p->scene) atIndex:0];
    [enc setTexture:_air atIndex:0];
    [enc setTexture:_skyView atIndex:1];
    [enc setTexture:_noise atIndex:2];
    [enc setTexture:_cloudTransmission atIndex:3];
    [enc dispatchThreads:MTLSizeMake(w,h,1) threadsPerThreadgroup:MTLSizeMake(8,8,1)];
    [enc endEncoding];
    return YES;
}
-(BOOL)render:(MTLRenderPassDescriptor*)pass drawable:(id<CAMetalDrawable>)drawable {
    Packet p={0};
    if(!_callback(_context,&input,&p,_adv))return NO;
    memset(input.hits,0,sizeof(input.hits));
    input.pressed=false; input.released=false; input.rightPressed=false;input.scroll=0;
    // Commands retain these immutable buffers, so a new craft can replace both
    // without waiting for previous frames to leave the GPU.
    BOOL showModel=p.scene[34]>0 && p.activeCount>0;
    if(showModel && p.revision!=_revision){
        _model=[_device newBufferWithBytes:p.model length:32*p.modelCount options:MTLResourceStorageModeShared];
        _indices=[_device newBufferWithBytes:p.indices length:4*p.indexCount options:MTLResourceStorageModeShared];
        if(!_model||!_indices)return NO;
        _revision=p.revision;
    }
    size_t bytes=p.shapeCount*12, split=(bytes+255)&~(size_t)255, total=split+20*p.letterCount;
    size_t terrainOffset=(total+255)&~(size_t)255, terrainBytes=p.patchCount*81*32;
    total=terrainOffset+terrainBytes;
    int idx=_next;_next=(idx+1)%3;
    dispatch_semaphore_t available=_slots[idx];
    // The CPU may replace or write only a buffer whose prior reader has retired.
    dispatch_semaphore_wait(available,DISPATCH_TIME_FOREVER);
    if(!_buffers[idx]||_buffers[idx].length<total){
        _buffers[idx]=[_device newBufferWithLength:MAX(262144,total+total/2) options:MTLResourceStorageModeShared];
    }
    id<MTLBuffer> buf=_buffers[idx];
    id<MTLCommandBuffer> cmd=[_queue commandBuffer];
    if(!buf||!cmd){dispatch_semaphore_signal(available);return NO;}
    if(bytes)memcpy(buf.contents,p.shapes,bytes);
    if(p.letterCount)memcpy((char*)buf.contents+split,p.letters,p.letterCount*20);
    if(terrainBytes)memcpy((char*)buf.contents+terrainOffset,p.terrain,terrainBytes);
    BOOL outside=p.scene[2]!=0;
    if(outside&&![self encodeSky:cmd target:pass.colorAttachments[0].texture packet:&p]){
        dispatch_semaphore_signal(available);return NO;
    }
    id<MTLRenderCommandEncoder> enc=[cmd renderCommandEncoderWithDescriptor:pass];
    if(!enc){dispatch_semaphore_signal(available);return NO;}
    [enc setFragmentBytes:p.scene length:sizeof(p.scene) atIndex:0];
    [enc setFragmentTexture:outside?_skyView:_air atIndex:0];
    [enc setFragmentTexture:outside?_cloudTransmission:_air atIndex:1];
    if(p.patchCount){
        [enc setRenderPipelineState:_pipelines[5]];
        [enc setFragmentTexture:_noise atIndex:2];
        [enc setDepthStencilState:_depth];
        [enc setVertexBuffer:buf offset:terrainOffset atIndex:0];
        [enc setVertexBytes:p.scene length:sizeof(p.scene) atIndex:2];
        [enc drawIndexedPrimitives:MTLPrimitiveTypeTriangle indexCount:8*8*6 indexType:MTLIndexTypeUInt16
                       indexBuffer:_grid indexBufferOffset:0 instanceCount:p.patchCount];
    }
    // Reversed depth leaves zero only where the sky is still visible.
    [enc setDepthStencilState:_background];
    [enc setRenderPipelineState:_pipelines[0]];
    [enc drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
    [enc setDepthStencilState:nil];
    if(showModel){
        [enc setRenderPipelineState:_pipelines[3]];
        [enc setDepthStencilState:_depth];
        [enc setVertexBuffer:_model offset:0 atIndex:0];
        [enc setVertexBytes:p.scene length:sizeof(p.scene) atIndex:2];
        [enc drawIndexedPrimitives:MTLPrimitiveTypeTriangle indexCount:p.activeCount indexType:MTLIndexTypeUInt32
                       indexBuffer:_indices indexBufferOffset:0];
        // setVertexBytes copies each pose immediately. Keep the original
        // camera uniforms intact for the navball and subsequent passes.
        if(p.debrisCount){
            float scene[84];
            memcpy(scene,p.scene,sizeof(scene));
            for(size_t j=0;j<p.debrisCount;j++){
                const DebrisDraw *d=&p.debris[j];
                memcpy(scene+56,d->pose,sizeof(d->pose));
                [enc setVertexBytes:scene length:sizeof(scene) atIndex:2];
                [enc drawIndexedPrimitives:MTLPrimitiveTypeTriangle indexCount:d->count indexType:MTLIndexTypeUInt32
                               indexBuffer:_indices indexBufferOffset:sizeof(uint32_t)*d->first];
            }
        }
        [enc setDepthStencilState:nil];
    }
    if(p.scene[82]>0){
        [enc setRenderPipelineState:_pipelines[4]];
        [enc setVertexBytes:p.scene length:sizeof(p.scene) atIndex:2];
        [enc drawPrimitives:MTLPrimitiveTypeTriangleStrip vertexStart:0 vertexCount:4];
    }
    float size[2]={input.w,input.h};
    [enc setVertexBytes:size length:sizeof(size) atIndex:1];
    if(p.shapeCount){
        [enc setRenderPipelineState:_pipelines[1]];
        [enc setVertexBuffer:buf offset:0 atIndex:0];
        [enc drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:p.shapeCount];
    }
    if(p.letterCount){
        [enc setRenderPipelineState:_pipelines[2]];
        [enc setVertexBuffer:buf offset:split atIndex:0];
        [enc setFragmentTexture:_atlas atIndex:0];
        [enc drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:p.letterCount];
    }
    [enc endEncoding];
    if(drawable)[cmd presentDrawable:drawable];
    // Only the semaphore is captured. No context, input or Rust memory escapes.
    [cmd addCompletedHandler:^(id<MTLCommandBuffer> done){
        dispatch_semaphore_signal(available);
        if(done.error)NSLog(@"Metal submission error: %@",done.error);
    }];
    [cmd commit];
    if(!drawable){[cmd waitUntilCompleted];return cmd.status==MTLCommandBufferStatusCompleted;}
    return YES;
}
-(void)mtkView:(MTKView*)view drawableSizeWillChange:(CGSize)sz{}
-(void)drawInMTKView:(MTKView*)view {
    if(_drawing||_failed||![NSThread isMainThread])return;
    _drawing=YES;
    @autoreleasepool{
        MTLRenderPassDescriptor *pass=view.currentRenderPassDescriptor;
        id<CAMetalDrawable> drawable=view.currentDrawable;
        CFTimeInterval now=CACurrentMediaTime();
        input.dt=_last?MIN(now-_last,0.1):0.;
        _last=now;
        if(pass && drawable && view.bounds.size.width>0 && view.bounds.size.height>0){
            input.w=view.bounds.size.width; input.h=view.bounds.size.height;
            // A left press belongs to its event location, even if the cursor
            // moves before the next frame. Keep polling for hover and drag.
            if(!input.pressed){
                NSPoint mouse=[view convertPoint:view.window.mouseLocationOutsideOfEventStream fromView:nil];
                input.x=mouse.x;input.y=input.h-mouse.y;
            }
            if(![self render:pass drawable:drawable]){_failed=YES;[NSApp stop:nil];}
        }
    }
    _drawing=NO;
}
-(void)windowDidResignKey:(NSNotification*)n {
    memset(input.keys,0,sizeof(input.keys));input.down=false;input.rightDown=false;input.released=true;input.releaseControl=false;
}
-(void)windowWillClose:(NSNotification*)n{[NSApp stop:nil];}
-(NSApplicationTerminateReply)applicationShouldTerminate:(NSApplication*)sender{[sender stop:nil];return NSTerminateCancel;}
-(BOOL)capture:(NSString*)path width:(NSUInteger)w height:(NSUInteger)h{
    input.w=w;input.h=h;input.x=-1;input.y=-1;
    MTLTextureDescriptor *d=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatBGRA8Unorm width:w height:h mipmapped:NO];
    d.storageMode=MTLStorageModeShared;
    d.usage=MTLTextureUsageRenderTarget;
    id<MTLTexture> dest=[_device newTextureWithDescriptor:d];
    MTLRenderPassDescriptor *pass=[MTLRenderPassDescriptor renderPassDescriptor];
    MTLRenderPassColorAttachmentDescriptor *c=pass.colorAttachments[0];
    c.loadAction=MTLLoadActionDontCare;
    if(_samples>1){
        d.textureType=MTLTextureType2DMultisample;d.sampleCount=_samples;d.storageMode=MTLStorageModePrivate;
        c.texture=[_device newTextureWithDescriptor:d];c.resolveTexture=dest;
        c.storeAction=MTLStoreActionMultisampleResolve;
    }else{c.texture=dest;c.storeAction=MTLStoreActionStore;}
    d.pixelFormat=MTLPixelFormatDepth32Float;
    d.storageMode=MTLStorageModePrivate;
    pass.depthAttachment.texture=[_device newTextureWithDescriptor:d];
    pass.depthAttachment.clearDepth=0.;
    pass.depthAttachment.loadAction=MTLLoadActionClear;
    pass.depthAttachment.storeAction=MTLStoreActionDontCare;
    if(!c.texture||!dest||!pass.depthAttachment.texture||![self render:pass drawable:nil])return NO;
    CGColorSpaceRef colors=CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef ctx=CGBitmapContextCreate(NULL,w,h,8,w*4,colors,kCGBitmapByteOrder32Little|kCGImageAlphaPremultipliedFirst);
    CGColorSpaceRelease(colors);
    if(!ctx)return NO;
    [dest getBytes:CGBitmapContextGetData(ctx) bytesPerRow:w*4 fromRegion:MTLRegionMake2D(0,0,w,h) mipmapLevel:0];
    CGImageRef image=CGBitmapContextCreateImage(ctx);
    CGImageDestinationRef file=CGImageDestinationCreateWithURL((__bridge CFURLRef)[NSURL fileURLWithPath:path],CFSTR("public.png"),1,NULL);
    BOOL ok=NO;
    if(image && file){CGImageDestinationAddImage(file,image,NULL);ok=CGImageDestinationFinalize(file);}
    if(file)CFRelease(file);if(image)CGImageRelease(image);CGContextRelease(ctx);
    return ok;
}
@end

bool kl_run(void *ctx,Callback callback,const char *title,uint32_t width,uint32_t height,bool capture,const char *shader){
    @autoreleasepool {
        if(![NSThread isMainThread])return false;
        id<MTLDevice> device=MTLCreateSystemDefaultDevice();
        if(!device){NSLog(@"No Metal device available");return false;}
        NSUInteger samples=[device supportsTextureSampleCount:4]?4:1;
        Renderer *renderer=[Renderer new];
        if(![renderer setup:device shader:[NSString stringWithUTF8String:shader] cb:callback host:ctx samples:samples])return false;
        NSString *name=[NSString stringWithUTF8String:title];
        if(capture)return [renderer capture:name width:width height:height];
        NSApplication *app=[NSApplication sharedApplication];
        [app setActivationPolicy:NSApplicationActivationPolicyRegular];
        app.delegate=renderer;
        NSMenu *menu=[NSMenu new];
        NSMenuItem *appItem=[NSMenuItem new];[menu addItem:appItem];
        NSMenu *submenu=[NSMenu new];
        [submenu addItemWithTitle:@"Quit Klone" action:@selector(terminate:) keyEquivalent:@"q"];
        appItem.submenu=submenu;app.mainMenu=menu;
        NSRect bounds=NSScreen.mainScreen.visibleFrame;
        NSRect rect=NSMakeRect(0,0,MIN(width,bounds.size.width-24),MIN(height,bounds.size.height-48));
        NSWindow *window=[[NSWindow alloc]initWithContentRect:rect styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskClosable|NSWindowStyleMaskMiniaturizable|NSWindowStyleMaskResizable backing:NSBackingStoreBuffered defer:NO];
        window.releasedWhenClosed=NO;
        window.title=name;
        window.contentMinSize=NSMakeSize(1050,680);
        GameView *view=[[GameView alloc]initWithFrame:rect device:device];
        view.controls=&renderer->input;
        view.clearDepth=0.;
        view.depthStencilPixelFormat=MTLPixelFormatDepth32Float;
        view.colorPixelFormat=MTLPixelFormatBGRA8Unorm;view.sampleCount=samples;
        view.preferredFramesPerSecond=60;
        view.delegate=renderer; window.delegate=renderer;
        window.contentView=view;
        [window center];[window makeKeyAndOrderFront:nil];[window makeFirstResponder:view];
        [app activateIgnoringOtherApps:YES];
        [app run];
        view.paused=YES;view.delegate=nil;view.controls=NULL;window.delegate=nil;app.delegate=nil;
        [window orderOut:nil];
        return !renderer.failed;
    }
}
