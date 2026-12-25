#pragma once

#include <AK/StringView.h>

#include <LibURL/URL.h>

namespace Elaris::Shields {

inline bool is_youtube_site(URL::URL const& url) {
    return url.scheme() == "https"sv &&
           url.serialized_host().is_one_of("www.youtube.com"sv, "youtube.com"sv, "m.youtube.com"sv,
                                           "www.youtube-nocookie.com"sv);
}

inline constexpr auto youtube_player_filter = R"js((() => {
    function removeAds(player) {
        if (!player?.videoDetails?.videoId || !player.playabilityStatus)
            return;
        delete player.adPlacements;
        delete player.adSlots;
        delete player.playerAds;
        delete player.adBreakHeartbeatParams;
    }

    function filter(data) {
        removeAds(data);
        removeAds(data?.playerResponse);
        return data;
    }

    let initial;
    Object.defineProperty(window, "ytInitialPlayerResponse", {
        configurable: true,
        enumerable: true,
        get() { return initial; },
        set(value) { initial = filter(value); }
    });

    const parse = JSON.parse;
    JSON.parse = function parsePlayer(text, reviver) {
        return filter(parse(text, reviver));
    };
    const json = Response.prototype.json;
    Response.prototype.json = function () {
        return json.call(this).then(filter);
    };
})())js"sv;

} // namespace Elaris::Shields
