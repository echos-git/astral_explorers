// Development reloads must retain the argument contract of the embedded
// shader. A byte count alone misses swapped fields of the same size.
static const MTLPipelineOption Reflection =
    MTLPipelineOptionBindingInfo | MTLPipelineOptionBufferTypeInfo;

static NSDictionary *bindingLayout(NSArray<id<MTLBinding>> *bindings){
    if(!bindings)return nil;
    NSMutableDictionary *layout=[NSMutableDictionary dictionary];
    for(id<MTLBinding> b in bindings){
        if(!b.argument)continue;
        NSArray *slot=@[@(b.type),@(b.index)];
        NSMutableArray *fields=[NSMutableArray arrayWithArray:@[b.name,@(b.access),@(b.used)]];
        if(b.type==MTLBindingTypeBuffer){
            id<MTLBufferBinding> buf=(id<MTLBufferBinding>)b;
            [fields addObjectsFromArray:@[@(buf.bufferAlignment),@(buf.bufferDataSize),@(buf.bufferDataType)]];
            if(buf.bufferDataType==MTLDataTypeStruct){
                // All current bridge records are flat, with no pointers
                // or nested arrays. Refuse any new layout until a rebuild.
                if(!buf.bufferStructType.members.count)return nil;
                for(MTLStructMember *member in buf.bufferStructType.members){
                    if(member.dataType==MTLDataTypeStruct || member.dataType==MTLDataTypeArray ||
                       member.dataType==MTLDataTypePointer)return nil;
                    [fields addObject:@[member.name,@(member.offset),@(member.dataType)]];
                }
            }
        }else if(b.type==MTLBindingTypeTexture){
            id<MTLTextureBinding> tex=(id<MTLTextureBinding>)b;
            [fields addObjectsFromArray:@[@(tex.textureType),@(tex.textureDataType),
                                          @(tex.arrayLength),@(tex.depthTexture)]];
        }else return nil;
        if(layout[slot])return nil;
        layout[slot]=fields;
    }
    return layout;
}
