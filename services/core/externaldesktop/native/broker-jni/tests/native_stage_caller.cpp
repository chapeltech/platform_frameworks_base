// Real PRIVATE C ABI caller. No mocks, JNI/global-authority coupling, OS hooks,
// lease issuer, transaction or input admission. Rust owns the borrowed witness.
#ifdef NDEBUG
#error "Actual facade caller requires assertions AND their calls enabled"
#endif
#include "external_desktop_native_stage.h"
#include <algorithm>
#include <cassert>
#include <initializer_list>
#include <limits>
#include <memory>
#include <vector>

namespace {
template<class S,class T> S view(const std::vector<T>& v) { return {v.data(),v.size()}; }
const WsKey first{42,7,10,1}, cleared{42,8,11,2};
const WsEndpoint source{100,11}, destination{200,22};
const WsRect region{0,100,64,400};
const WsStock stock{0x200,0,1};

struct Inputs {
    std::vector<int64_t> current{42,9,2,2,1,
        100,2,0,0,1024,768,160,1,42, 200,3,0,0,1280,720,320,1,42,
        7,100,900,100,1088,400,1,1,1,1,1,0};
    std::vector<int64_t> desired{42,9,2,100,7,1,0, 7,100,900,100,1088,400,1,1,0};
    std::vector<int64_t> environment{42,9,2,2,0,
        100,2,0,0,1024,768,160,1,42, 200,3,0,0,1280,720,320,1,42};
    std::vector<uint8_t> package{'o','r','g','.','w','o','n','a','d','.','d','e','s','k','t','o','p'};
    std::vector<uint32_t> roots{3,14};
    std::vector<WsRect> rects{region};
    std::vector<WsOrigin> origins{{100,0,0},{200,1024,0}};
    std::vector<WsSeam> seams{{source,destination,WS_RIGHT,0,720}};
    std::vector<WsOutput> outputs{{100,11,0},{200,22,0}};
    std::vector<WsChild> children{{7,1000,111,9,10},{7,1001,112,9,10}};
    std::vector<WsClaim> claims;
    std::vector<WsRelease> releases;
    std::vector<WsReplica> replicas;
    std::vector<WsBinding> bindings;
    std::vector<WsWindow> windows;
    WsKey key=first;
    explicit Inputs(bool remove=false) {
        WsClaim root{};root.key=1;root.generation=42;root.kind=WS_ROOT_CLAIM;root.lifetime=10000;
        root.root_id=14;root.source=source;root.destination=destination;root.roots=view<WsRoots>(roots);claims.push_back(root);
        for (int n=0;n<2;++n) {WsClaim w{};w.key=2+n;w.generation=42;w.kind=WS_WINDOW_CLAIM;w.lifetime=10501+n;
            w.window_id=501+n;w.source_layer=111+n;w.channel=9;w.client=10;w.destination=destination;w.root_claim=1;claims.push_back(w);}
        if (remove) {key=cleared;current[1]=10;desired[1]=10;desired[9]=100;desired[11]=288;}
        else {
            replicas.push_back({77,7,100,200,{124,0,188,300},region,1,0,source,destination,view<WsRoots>(roots),1});
            for (int n=0;n<2;++n) bindings.push_back({uint64_t(1000+n),77,{1,0,0,1,0,100},region,view<WsRects>(rects),stock});
        }
    }
    WsLive live(int64_t report=2,bool applied=true,bool removal=true) {
        WsLive l{};l.uid=10152;l.user=0;l.package_name=view<WsBytes>(package);std::fill_n(l.signer,32,0xab);
        l.active_user=0;l.enabled=1;l.now=100;l.environment_snapshot=view<WsLongs>(environment);l.current=view<WsLongs>(current);
        l.outputs=view<WsOutputs>(outputs);l.children=view<WsChildren>(children);l.prepared=1;l.prepared_key=key;
        l.prepared_desired=view<WsLongs>(desired);l.prepared_origins=view<WsOrigins>(origins);l.prepared_seams=view<WsSeams>(seams);
        l.applied=applied;l.applied_key=key;l.reported_sequence=report;l.applied_origins=view<WsOrigins>(origins);l.applied_seams=view<WsSeams>(seams);
        l.removal_committed_and_reported=removal;l.registry_revision=1;l.claims=view<WsClaims>(claims);l.releases=view<WsReleases>(releases);return l;
    }
    void actual() {current[1]=key.geometry;if(key.epoch==2){current[25]=100;current[27]=288;}}
    WsStage stage() {return {key,42,10152,0,1000,view<WsLongs>(current),view<WsLongs>(desired),view<WsOrigins>(origins),
        view<WsReplicas>(replicas),view<WsBindings>(bindings),view<WsSeams>(seams)};}
    WsIdentity identity(int n=0,bool tagged=true) {return {501+n,uint64_t(10501+n),9,10,destination,uint8_t(tagged),key,77,1,uint32_t(111+n),view<WsRoots>(roots)};}
    WsBatch batch(int64_t sequence,bool dropped) {
        if(key.epoch==1) for(int n=0;n<2;++n) windows.push_back({identity(n),{1,0,0,1,0,100},region,view<WsRects>(rects),stock,uint8_t(dropped)});
        return {sequence,100,1,view<WsWindows>(windows)};
    }
    void poison() {
        std::fill(current.begin(),current.end(),-999);std::fill(desired.begin(),desired.end(),-999);
        std::fill(roots.begin(),roots.end(),0);std::fill(rects.begin(),rects.end(),WsRect{});
        claims.clear();children.clear();outputs.clear();replicas.clear();bindings.clear();windows.clear();
        current.clear();desired.clear();roots.clear();rects.clear();
        current.shrink_to_fit();desired.shrink_to_fit();roots.shrink_to_fit();rects.shrink_to_fit();
    }
};
using Context=std::unique_ptr<ExternalDesktopStageContext,decltype(&external_desktop_stage_destroy)>;
}

extern "C" int external_desktop_stage_cpp_caller(const ExternalDesktopStageAuthority* authority) {
    {Context negative(external_desktop_stage_create(),external_desktop_stage_destroy);WsResult result{};
        {Inputs in;auto live=in.live();auto stage=in.stage();live.enabled=2;
            assert(!external_desktop_stage_submit(negative.get(),authority,&live,&stage,&result));}
        {Inputs in;in.claims[0].kind=99;auto live=in.live();auto stage=in.stage();
            assert(!external_desktop_stage_submit(negative.get(),authority,&live,&stage,&result));}
        {Inputs in;in.bindings[0].transform[0]=std::numeric_limits<float>::quiet_NaN();auto live=in.live();auto stage=in.stage();
            assert(external_desktop_stage_submit(negative.get(),authority,&live,&stage,&result));
            assert(result.refusal==WS_INVALID&&result.phase==WS_EMPTY); /* real core, not boundary rejection */}}
    Context owner(external_desktop_stage_create(),external_desktop_stage_destroy);assert(owner);
    WsResult out{};
    {Inputs in;auto l=in.live();auto s=in.stage();assert(external_desktop_stage_submit(owner.get(),authority,&l,&s,&out));
        assert(out.phase==WS_PENDING_DROP&&out.refusal==WS_NO_REFUSAL);in.poison();}
    {Inputs in;in.actual();auto l=in.live(1);auto b=in.batch(1,true);assert(external_desktop_stage_observe(owner.get(),authority,&l,first,&b,&out));
        assert(out.transition==WS_ENABLE_OWNED_DROP);in.poison();}
    {Inputs in;in.actual();auto l=in.live(2);auto b=in.batch(2,false);assert(external_desktop_stage_observe(owner.get(),authority,&l,first,&b,&out));
        assert(out.transition==WS_ACTIVATED&&out.phase==WS_ACTIVE);in.poison();}
    {Inputs in;in.actual();auto l=in.live(2);auto id=in.identity();assert(external_desktop_stage_route(owner.get(),authority,&l,&id,&out));assert(out.route==WS_VALID);}
    // Candidate survives the caller freeing BOTH its full Window batch and
    // regions while independently applied geometry is still unavailable.
    {Inputs in;in.actual();auto l=in.live(3,false);auto b=in.batch(3,false);assert(external_desktop_stage_observe(owner.get(),authority,&l,first,&b,&out));
        assert(out.refusal==WS_GEOMETRY_CHANGED);in.poison();}
    {Inputs in;in.actual();auto l=in.live(3);assert(external_desktop_stage_progress(owner.get(),authority,&l,&out));assert(out.transition==WS_REFRESHED);}
    {Inputs in;in.actual();auto l=in.live(3);auto b=in.batch(2,false);assert(external_desktop_stage_observe(owner.get(),authority,&l,first,&b,&out));assert(out.refusal==WS_STALE);}
    // Removal-only successor: ONE real full absence batch, then independent
    // commit/report witness. Old lifetime claims remain, never latest-N loss.
    {Inputs in(true);auto l=in.live(3);l.applied_key=first;auto s=in.stage();assert(external_desktop_stage_submit(owner.get(),authority,&l,&s,&out));assert(out.refusal==WS_NO_REFUSAL);in.poison();}
    {Inputs in(true);in.actual();auto l=in.live(4,true,false);auto b=in.batch(4,false);assert(external_desktop_stage_observe(owner.get(),authority,&l,cleared,&b,&out));assert(out.refusal==WS_GEOMETRY_CHANGED);in.poison();}
    {Inputs in(true);in.actual();auto l=in.live(4);assert(external_desktop_stage_progress(owner.get(),authority,&l,&out));assert(out.transition==WS_ACTIVATED);}
    {Inputs in(true);in.actual();auto l=in.live(4);auto id=in.identity(0,false);id.has_lineage=0;
        assert(external_desktop_stage_route(owner.get(),authority,&l,&id,&out));assert(out.route==WS_BLOCKED);}
    {Inputs in(true);in.actual();in.claims.clear();auto l=in.live(4);l.registry_revision=2;
        assert(external_desktop_stage_reconcile(owner.get(),authority,&l,&out));assert(out.refusal==WS_CLAIMS_CHANGED);}
    for(bool drained:{false,true}) {Inputs in(true);in.actual();for(const auto& c:in.claims)in.releases.push_back({c,1,5,4,1,uint8_t(drained)});
        in.claims.clear();auto l=in.live(4);l.registry_revision=2;assert(external_desktop_stage_reconcile(owner.get(),authority,&l,&out));
        assert(out.refusal==(drained?WS_NO_REFUSAL:WS_CLAIMS_CHANGED));in.poison();}
    {Inputs in(true);in.actual();for(auto& c:in.claims){c.key+=3;if(c.kind==WS_WINDOW_CLAIM)c.root_claim=4;}
        auto l=in.live(4);l.registry_revision=3;assert(external_desktop_stage_reconcile(owner.get(),authority,&l,&out));
        assert(out.refusal==WS_CLAIMS_CHANGED); /* released lifetimes cannot recycle */}
    {Inputs in(true);in.actual();in.claims.clear();auto l=in.live(4);l.registry_revision=2;
        // Same accepted registry includes exact release rows, not only rows[].
        (void)l;assert(external_desktop_stage_revoke(owner.get(),42,&out));assert(out.revoked&&out.phase==WS_REVOKED);}
    // Refusal-side terminal mutation survives checkpoint/reborrow. Restoring
    // the old environment must not resurrect the now-retired generation.
    Context second(external_desktop_stage_create(),external_desktop_stage_destroy);
    {Inputs in;auto l=in.live();auto s=in.stage();assert(external_desktop_stage_submit(second.get(),authority,&l,&s,&out));assert(out.refusal==WS_NO_REFUSAL);}
    {Inputs in;in.actual();auto l=in.live(5);auto b=in.batch(5,false);assert(external_desktop_stage_observe(second.get(),authority,&l,first,&b,&out));
        assert(out.refusal==WS_NOT_DROPPED);in.poison();}
    {Inputs in;in.actual();auto l=in.live(4);auto b=in.batch(4,true);assert(external_desktop_stage_observe(second.get(),authority,&l,first,&b,&out));
        assert(out.refusal==WS_STALE); /* rejected newer callback still advanced watermark */}
    {Inputs in;in.claims.clear();auto l=in.live();l.locked=1;assert(external_desktop_stage_reconcile(second.get(),authority,&l,&out));assert(out.phase==WS_REVOKED);}
    {Inputs in;in.current[1]=10;in.desired[1]=10;in.key=WsKey{42,8,11,2};
        auto l=in.live(5);l.applied_key=first;auto s=in.stage();
        assert(external_desktop_stage_submit(second.get(),authority,&l,&s,&out));
        assert(out.refusal==WS_REFUSED_REVOKED&&out.phase==WS_REVOKED&&!out.has_active&&!out.has_pending);}
    Context third(external_desktop_stage_create(),external_desktop_stage_destroy);
    {Inputs in;auto l=in.live();auto s=in.stage();assert(external_desktop_stage_submit(third.get(),authority,&l,&s,&out));assert(out.phase==WS_PENDING_DROP);}
    {Inputs in;auto l=in.live();l.claims.len=std::numeric_limits<size_t>::max();
        assert(!external_desktop_stage_reconcile(third.get(),authority,&l,&out)); /* rejected BEFORE reading oversized span */
        assert(!external_desktop_stage_reconcile(third.get(),authority,nullptr,&out));
        assert(external_desktop_stage_revoke(third.get(),42,&out));assert(out.revoked&&out.phase==WS_REVOKED);}
    {Inputs in;auto l=in.live();auto s=in.stage();assert(external_desktop_stage_submit(third.get(),authority,&l,&s,&out));assert(out.refusal==WS_REFUSED_REVOKED);}
    return 0;
}
