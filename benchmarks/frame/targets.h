// T08. Keep resolved color and a single sample of reversed depth for readback.
static id<MTLTexture> target(id<MTLDevice> dev,MTLPixelFormat format,NSUInteger w,NSUInteger h,NSUInteger samples){
    MTLTextureDescriptor *d=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format
        width:w height:h mipmapped:NO];
    d.usage=MTLTextureUsageRenderTarget;
    d.storageMode=MTLStorageModeShared;
    if(samples>1){
        d.storageMode=MTLStorageModePrivate;
        d.textureType=MTLTextureType2DMultisample;
        d.sampleCount=samples;
    }
    id<MTLTexture> texture=[dev newTextureWithDescriptor:d];
    require(texture!=nil,"test target allocation");
    return texture;
}

static MTLRenderPassDescriptor *passFor(Renderer *r,NSUInteger width,NSUInteger height){
    MTLRenderPassDescriptor *pass=[MTLRenderPassDescriptor renderPassDescriptor];
    MTLRenderPassColorAttachmentDescriptor *color=pass.colorAttachments[0];
    MTLRenderPassDepthAttachmentDescriptor *depth=pass.depthAttachment;
    color.texture=target(r->_device,MTLPixelFormatBGRA8Unorm,width,height,r->_samples);
    depth.texture=target(r->_device,MTLPixelFormatDepth32Float,width,height,r->_samples);
    color.loadAction=MTLLoadActionDontCare;
    depth.loadAction=MTLLoadActionClear;depth.clearDepth=0;
    if(r->_samples>1){
        color.resolveTexture=target(r->_device,color.texture.pixelFormat,width,height,1);
        depth.resolveTexture=target(r->_device,depth.texture.pixelFormat,width,height,1);
        depth.depthResolveFilter=MTLMultisampleDepthResolveFilterSample0;
        color.storeAction=depth.storeAction=MTLStoreActionMultisampleResolve;
    }else color.storeAction=depth.storeAction=MTLStoreActionStore;
    return pass;
}
