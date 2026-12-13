#pragma once
#include <cstring>

// Adapted from VODKA 0.7.0 (ad61e45734ef, d3d12ma/shim.cpp). Use fixed,
// thread-local storage to avoid taking a shared lock on the streaming path.
// texheap::ALLOCATOR retains its D3D12 device for the process lifetime.
// Only the single-description, node-zero allocation query is cached.
template<class Device>
static D3D12_RESOURCE_ALLOCATION_INFO texture_allocation(Device* device, const D3D12_RESOURCE_DESC* desc) {
    // All fields participate. Descriptor padding is deliberately excluded.
    const UINT64 key[6] = {
        UINT64(desc->Dimension) | (UINT64(desc->Layout) << 32),
        desc->Alignment,
        desc->Width,
        UINT64(desc->Height) | (UINT64(desc->DepthOrArraySize) << 32) | (UINT64(desc->MipLevels) << 48),
        UINT64(desc->Format) | (UINT64(desc->Flags) << 32),
        UINT64(desc->SampleDesc.Count) | (UINT64(desc->SampleDesc.Quality) << 32)
    };
    struct Entry {
        Device* owner;
        UINT64 words[6];
        D3D12_RESOURCE_ALLOCATION_INFO info;
    };
    static thread_local Entry entries[256] = {};
    UINT64 hash = 0xcbf29ce484222325ULL;
    for (UINT64 word : key) {
        hash = (hash ^ word) * 0x100000001b3ULL;
        hash ^= hash >> 29;
    }
    Entry& slot = entries[hash & 255];
    if (slot.owner == device && std::memcmp(slot.words, key, sizeof(key)) == 0)
        return slot.info;

    const auto fresh = device->GetResourceAllocationInfo(0, 1, desc);
    // A refused 4 KiB request must go through the normal alignment fallback.
    if (fresh.SizeInBytes != UINT64_MAX && fresh.SizeInBytes && fresh.Alignment) {
        slot.owner = device;
        std::memcpy(slot.words, key, sizeof(key));
        slot.info = fresh;
    }
    return fresh;
}
