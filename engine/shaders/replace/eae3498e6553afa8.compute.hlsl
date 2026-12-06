#define CLASS_VARIANT 0
#define WRITE_LIST 0
// Logical wave64 tile classification using group-shared bitsets.
// Preserves the 1024-thread group, table bindings and class ordering.
// Every lane participates in all group barriers, including out-of-bounds lanes.
cbuffer UserData : register(b0, space0) { uint4 ud[2]; };
ByteAddressBuffer table_lists : register(t252, space1);
ByteAddressBuffer view_shifts : register(t253, space1);
static const uint NULL_SLOT = 999999u;
static const uint HEAP_VIEW_SLOT = 606783u;
static const uint MAX_BYTE = 2147483584u;
static const uint MAX_ELEMENT = 134217727u;
groupshared uint ballots[800];
#if WRITE_LIST
groupshared uint prefix[800];
groupshared uint starts[25];
groupshared uint bases[25];
#endif
uint list_word(uint table, uint offset) {
    return table_lists.Load(min(((table + offset) >> 5u) << 2u, MAX_BYTE));
}
uint shifted(uint e, uint offset) {
    uint shift = (e >> 31u) ? (e << 4u) : view_shifts.Load(min(e, 2097151u) << 2u);
    uint sum = offset + shift;
    return min(sum < shift ? offset : sum, MAX_BYTE);
}
void divide(uint n, uint d, out uint q, out uint r) {
    precise float rd = 1.0f / float(d);
    precise float rds = 4294966784.0f * rd;
    uint e = uint(rds);
    q = uint((uint64_t(n) * uint64_t(e + uint((uint64_t(e) * uint64_t((0u - d) * e)) >> 32ull))) >> 32ull);
    r = n - q * d;
    if (d <= r) { r -= d; q += 1u; }
    if (d <= r) { r -= d; q += 1u; }
}
uint classify(uint word, uint flags) {
    if ((word & 1u) == 0u) return 0u;
    bool b10 = (word & 1024u) != 0u;
    bool b11 = (word & 2048u) != 0u;
    uint c0, c1;
#if CLASS_VARIANT
    if ((word & 2u) == 0u) {
        if ((word & 32768u) == 0u)
            c0 = b11 ? (b10 ? 15u : 10u) : (b10 ? 6u : 1u);
        else c0 = (b11 ? 16u : 7u) + uint(b10);
    } else c0 = (b11 ? 9u : 0u) + (b10 ? 4u : 0u);
    uint v = (flags >> 22u) & 3u;
    if ((flags & (1u << 18u)) && (word & 64u)) v = v == 0u ? 0u : v - 1u;
    if ((flags & 128u) == 0u) v = min(2u, v + ((word >> 4u)&1u) + ((word >> 5u)&1u));
    c1 = 22u + v;
    return (1u << c0) | (c1 < 25u ? 1u << c1 : 0u);
#else
    bool a = (word & 512u) == 0u && ((word & 16u) | ((flags >> 8u)&1u)) != 0u;
    if ((word & 2u) == 0u)
        c0 = b11 ? (b10 ? 15u : a ? 12u : 10u) : (b10 ? 6u : a ? 3u : 1u);
    else c0 = b11 ? (a ? (b10 ? 14u : 11u) : (b10 ? 13u : 9u))
                   : (a ? (b10 ? 5u : 2u) : (b10 ? 4u : 0u));
    c1 = 18u + ((word >> 6u)&1u) + ((word & 8192u) ? 2u : 0u);
    return (1u << c0) | ((word & 0x2004u) != 0u ? 1u << c1 : 0u);
#endif
}
[numthreads(1024,1,1)]
void main(uint3 group_id : SV_GroupID, uint t : SV_GroupIndex) {
    uint table0=ud[1].x, table1=ud[1].y, group=group_id.x+ud[1].z;
    uint ce=list_word(table1,96u);
    bool heap=(ce>>31u)!=0u;
    ByteAddressBuffer cv=ResourceDescriptorHeap[min(heap?HEAP_VIEW_SLOT:ce,NULL_SLOT)];
    uint4 k=cv.Load4(min(heap?ce<<4u:0u,MAX_BYTE));
    uint count=k.y, width=k.z;
    // The original division is undefined at width zero. Do not access its buffers.
    if(width==0u) return;
    uint se=list_word(table1,0u);
    ByteAddressBuffer sv=ResourceDescriptorHeap[min(se,NULL_SLOT)];
    float edge_x=asfloat(sv.Load(shifted(se,68u)));
    float edge_y=asfloat(sv.Load(shifted(se,72u)));
    uint first=group<<10u, x0,y0;
    divide(first,width,y0,x0);
    // Output is defined by the original only when logical lane zero is live.
    bool live0=first<count && edge_x>float(x0<<4u) && edge_y>float(y0<<4u);
    if(!live0) return;
    uint gid=first+t,x,y;
    divide(gid,width,y,x);
    bool live=gid<count && edge_x>float(x<<4u) && edge_y>float(y<<4u);
    RWBuffer<float4> words=ResourceDescriptorHeap[min(list_word(table0,1920u),NULL_SLOT)];
    uint word=0u;
    if(live) word=asuint(words[min((count<<1u)+gid,MAX_ELEMENT)].x);
    uint mask=live?classify(word,k.x):0u;
    uint h=t>>5u, lane=t&31u, bit=1u<<lane;
    if(t<800u) ballots[t]=0u;
    GroupMemoryBarrierWithGroupSync();
    uint remain=mask;
    while(remain!=0u) {
        uint c=firstbitlow(remain);
        InterlockedOr(ballots[c*32u+h],bit);
        remain &= remain-1u;
    }
    GroupMemoryBarrierWithGroupSync();
    if(t<25u) {
        uint sum=0u;
        [unroll] for(uint j=0u;j<32u;++j) {
            uint at=t*32u+j;
#if WRITE_LIST
            prefix[at]=sum;
#endif
            sum+=countbits(ballots[at]);
        }
        uint be=list_word(table1,64u);
        RWByteAddressBuffer bv=ResourceDescriptorHeap[min(be,NULL_SLOT)];
#if WRITE_LIST
        starts[t]=bv.Load(shifted(be,group*100u+t*4u));
        uint fe=list_word(table1,32u);
        RWByteAddressBuffer fv=ResourceDescriptorHeap[min(fe,NULL_SLOT)];
        bases[t]=fv.Load(shifted(fe,t*8u));
#else
        bv.Store(shifted(be,group*100u+t*4u),sum);
#endif
    }
#if WRITE_LIST
    GroupMemoryBarrierWithGroupSync();
    uint value=(y<<8u)|x|(word<<16u);
    while(mask!=0u) {
        uint c=firstbitlow(mask), at=c*32u+h;
        uint rank=prefix[at]+countbits(ballots[at]&(bit-1u));
        words[min(bases[c]+starts[c]+rank,MAX_ELEMENT)]=asfloat(uint4(value,value,value,value));
        mask &= mask-1u;
    }
#endif
}