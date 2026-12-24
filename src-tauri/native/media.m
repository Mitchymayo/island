// Reads and controls whatever is playing on the Mac, in any app. macOS only answers these
// calls for its own programs, so /usr/bin/perl loads this file and calls np_run. Input comes
// in the environment, the answer is one line of JSON on standard output.
#import <Foundation/Foundation.h>
#import <dlfcn.h>

static void *lib;
#define FN(type, name) ((type)dlsym(lib, name))

static id clean(id v) { return v ?: [NSNull null]; }

__attribute__((visibility("default"))) void np_run(void) {
  @autoreleasepool {
    lib = dlopen("/System/Library/PrivateFrameworks/MediaRemote.framework/MediaRemote", RTLD_NOW);
    if (!lib) return;
    NSDictionary *env = NSProcessInfo.processInfo.environment;
    NSString *cmd = env[@"ISLAND_CMD"], *value = env[@"ISLAND_VALUE"], *seen = env[@"ISLAND_SEEN"];
    if (cmd.length) {
      if ([cmd isEqual:@"seek"]) {
        void (*f)(double) = FN(void (*)(double), "MRMediaRemoteSetElapsedTime");
        if (f) f(value.doubleValue);
      } else if ([cmd isEqual:@"shuffle"] || [cmd isEqual:@"repeat"]) {
        void (*f)(int) = FN(void (*)(int), [cmd isEqual:@"shuffle"] ? "MRMediaRemoteSetShuffleMode" : "MRMediaRemoteSetRepeatMode");
        if (f) f(value.intValue);
      } else {
        NSNumber *n = @{@"play": @0, @"pause": @1, @"playpause": @2, @"next": @4, @"previous": @5}[cmd];
        Boolean (*f)(int, id) = FN(Boolean (*)(int, id), "MRMediaRemoteSendCommand");
        if (n && f) f(n.intValue, nil);
      }
      // The command is sent from another thread; leaving too soon drops it. An answer to a
      // question asked after it shows it went out, and slow players get a moment more.
      dispatch_semaphore_t sent = dispatch_semaphore_create(0);
      void (*ask)(dispatch_queue_t, void (^)(Boolean)) = FN(void (*)(dispatch_queue_t, void (^)(Boolean)), "MRMediaRemoteGetNowPlayingApplicationIsPlaying");
      if (ask) {
        ask(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^(Boolean p) { dispatch_semaphore_signal(sent); });
        dispatch_semaphore_wait(sent, dispatch_time(DISPATCH_TIME_NOW, 1000 * NSEC_PER_MSEC));
      }
      usleep(400000);
      return;
    }
    dispatch_queue_t q = dispatch_queue_create("np", DISPATCH_QUEUE_CONCURRENT);
    dispatch_group_t g = dispatch_group_create();
    __block NSDictionary *info = nil;
    __block BOOL playing = NO;
    __block NSString *bundle = nil, *name = nil;
    void (*getInfo)(dispatch_queue_t, void (^)(NSDictionary *)) = FN(void (*)(dispatch_queue_t, void (^)(NSDictionary *)), "MRMediaRemoteGetNowPlayingInfo");
    void (*getPlaying)(dispatch_queue_t, void (^)(Boolean)) = FN(void (*)(dispatch_queue_t, void (^)(Boolean)), "MRMediaRemoteGetNowPlayingApplicationIsPlaying");
    void (*getClient)(dispatch_queue_t, void (^)(id)) = FN(void (*)(dispatch_queue_t, void (^)(id)), "MRMediaRemoteGetNowPlayingClient");
    NSString *(*clientBundle)(id) = FN(NSString *(*)(id), "MRNowPlayingClientGetBundleIdentifier");
    NSString *(*clientParent)(id) = FN(NSString *(*)(id), "MRNowPlayingClientGetParentAppBundleIdentifier");
    NSString *(*clientName)(id) = FN(NSString *(*)(id), "MRNowPlayingClientGetDisplayName");
    if (!getInfo) return;
    dispatch_group_enter(g);
    getInfo(q, ^(NSDictionary *d) { info = [d copy]; dispatch_group_leave(g); });
    if (getPlaying) { dispatch_group_enter(g); getPlaying(q, ^(Boolean p) { playing = p; dispatch_group_leave(g); }); }
    if (getClient) {
      dispatch_group_enter(g);
      getClient(q, ^(id c) {
        if (c) {
          // A browser plays from a helper; its parent is the app people know.
          if (clientParent) bundle = clientParent(c);
          if (!bundle.length && clientBundle) bundle = clientBundle(c);
          if (clientName) name = clientName(c);
        }
        dispatch_group_leave(g);
      });
    }
    if (dispatch_group_wait(g, dispatch_time(DISPATCH_TIME_NOW, 1500 * NSEC_PER_MSEC))) return;
    #define KEY(k) info[@"kMRMediaRemoteNowPlayingInfo" k]
    NSString *title = KEY("Title");
    if (!title.length) { puts("null"); fflush(stdout); return; }
    double at = [KEY("ElapsedTime") doubleValue], rate = [KEY("PlaybackRate") doubleValue], total = [KEY("Duration") doubleValue];
    NSDate *stamp = KEY("Timestamp");
    if (playing && stamp) at += -stamp.timeIntervalSinceNow * (rate > 0 ? rate : 1);
    if (!isfinite(at) || at < 0) at = 0;
    if (!isfinite(total)) total = 0;
    if (total > 0 && at > total) at = total;
    NSString *key = [NSString stringWithFormat:@"%@|%@|%@", title, KEY("Artist") ?: @"", KEY("Album") ?: @""];
    NSData *art = KEY("ArtworkData");
    NSMutableDictionary *out = [@{
      @"key": key, @"title": title, @"artist": clean(KEY("Artist")), @"album": clean(KEY("Album")),
      @"position": @(at), @"duration": @(total), @"playing": @(playing),
      @"bundle": clean(bundle), @"app": clean(name),
      @"shuffle": clean(KEY("ShuffleMode")), @"repeat": clean(KEY("RepeatMode")),
    } mutableCopy];
    // The picture is only sent when it is new, or the first try had none yet.
    if (art.length && art.length < 6000000 && ![seen isEqual:key]) {
      out[@"art"] = [art base64EncodedStringWithOptions:0];
      out[@"art_type"] = KEY("ArtworkMIMEType") ?: @"image/jpeg";
    }
    NSData *json = [NSJSONSerialization dataWithJSONObject:out options:0 error:nil];
    if (json) { fwrite(json.bytes, 1, json.length, stdout); putchar('\n'); fflush(stdout); }
  }
}
