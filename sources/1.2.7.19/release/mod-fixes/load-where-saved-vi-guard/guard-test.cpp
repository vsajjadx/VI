#include "adapted/src/plugin.cpp"
#include <cassert>
#include <vector>
#include <limits>
static unsigned returned_queries=0;
static float rpos[3]={-2645.3f,840.1f,3.6f};
static std::vector<uint32_t> kinds;
static void fake_resp(NativeCtx* ctx){std::memcpy(ctx->result,rpos,sizeof rpos);}
static void fake_find(NativeCtx* ctx){++returned_queries;*ctx->result=0x11223344u;}
static void fake_callbacks(uint32_t n,const SaveCallback*,uint32_t kind){if(n)kinds.push_back(kind);}
static void reset(bool valid,int loading=1){
  s.enabled=true; s.blob_ready=valid; s.blob_x=rpos[0]; s.blob_y=rpos[1]; s.blob_z=rpos[2]; s.blob_slack=15.f;
  s.loading=loading; s.armed_ms=0; s.ped_known=false; s.blocked_at_arm=s.blocked.load(); returned_queries=0; kinds.clear();
  g.orig_respawn=fake_resp;g.orig_find=fake_find;g_orig_run_callbacks=fake_callbacks;cfg.carried_items=true;cfg.personal_vehicles=true;cfg.stolen_vehicles=true;
}
static void respawn(){uint64_t result[4]{};NativeCtx ctx{nullptr,result,0,0};on_respawn_coords(&ctx);}
static uint64_t query(float x,float y,float z,uint64_t lo=0x749c7d09u,uint64_t hi=4){uint64_t args[10]{};uint64_t result[8]{};args[1]=lo;args[2]=hi;float p[3]={x,y,z};std::memcpy(&args[3],p,sizeof p);NativeCtx ctx{args,result,10,0};on_find_spawn(&ctx);return result[0];}
int main(){
 const uint64_t orig=0x11223344u;
 // Exact seven-query failed QA trace: five near, distant home, zero; no mod blob.
 reset(false);respawn();assert(s.armed_ms.load()==0);for(int k=0;k<5;++k)assert(query(-2645.3f,840.2f,3.6f)==orig);assert(query(-481.f,1233.1f,250.f)==orig);assert(query(0,0,0)==orig);assert(returned_queries==7);assert(!stash_phase(0xc0000002u));
 g_vehicle_known=true;g_vehicle_script=1;g_vehicle_delegate=2;SaveCallback cb{2,{},1,2};on_run_callbacks(1,&cb,4);assert(kinds.size()==1 && kinds[0]==4);std::puts("PASS ordinary no-mod save: 7/7 vanilla, stash unchanged, callbacks unchanged");
 reset(true);respawn();assert(s.armed_ms.load()!=0);assert(query(-2645.3f,840.2f,3.6f)==0);for(int k=0;k<4;++k)assert(query(-2645.3f,840.2f,3.6f)==orig);assert(query(-481.f,1233.1f,250.f)==orig);assert(query(0,0,0)==orig);assert(returned_queries==6);assert(s.blocked.load()-s.blocked_at_arm.load()==1);std::puts("PASS valid save: only one near query blocked, all fallback queries returned to game");
 reset(true);respawn();assert(query(-481.f,1233.1f,250.f)==orig);assert(query(0,0,0)==orig);assert(query(-2645.3f,840.2f,3.6f,0,0)==orig);assert(query(-2645.3f,840.2f,std::numeric_limits<float>::quiet_NaN())==orig);assert(query(-2645.3f,840.2f,80.f)==orig);assert(query(-2645.3f,840.2f,3.6f)==0);std::puts("PASS distant, sentinel, invalid ped, NaN and wrong height do not consume budget");
 reset(true);respawn();const auto armed=s.armed_ms.load();respawn();assert(s.armed_ms.load()==armed);s.armed_ms=now_ms()-4000;assert(query(-2645.3f,840.2f,3.6f)==orig);std::puts("PASS repeat respawn cannot refresh budget/deadline; expiry passes through");
 reset(true);s.blob_x=1000;respawn();assert(s.armed_ms.load()==0);assert(query(-2645.3f,840.2f,3.6f)==orig);reset(true,0);respawn();assert(s.armed_ms.load()==0);reset(true);s.enabled=false;respawn();assert(s.armed_ms.load()==0);std::puts("PASS mismatch, not loading, exact load off fail open");
 reset(true);respawn();s.blob_ready=false;assert(query(-2645.3f,840.2f,3.6f)==orig);assert(!stash_phase(0xc0000002));std::puts("PASS generation validation revoked: hooks pass through");
 State state{};state.magic=kMagic;state.version=kVersion;state.size=sizeof state;state.character=kCharacters[0];state.px=rpos[0];state.py=rpos[1];state.pz=rpos[2];state.crc=state_crc(state,sizeof state);assert(state_ok(state,sizeof state));state.px+=1;assert(!state_ok(state,sizeof state));std::puts("PASS CRC validation rejects corrupted blob");
 assert(lws_guard::window(true,1,20,3020,0));assert(!lws_guard::window(true,1,20,3021,0));assert(!lws_guard::window(true,1,20,19,0));assert(!lws_guard::window(true,1,20,21,1));std::puts("PASS bounded window, monotonic time, one-query budget");
 std::puts("8 tests passed, 0 failed");return 0;
}
