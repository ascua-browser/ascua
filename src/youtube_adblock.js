// Scriptlet dedicado de Ascua para YouTube — inyectado a document-start.
// Equivale a lo que logran juntas las reglas +js(set/json-prune/replace-fetch)
// de uBlock: quitar los campos de anuncios del player response de YouTube,
// tanto del bootstrap (ytInitialPlayerResponse) como de las respuestas
// dinámicas de /youtubei/v1/player y /next (fetch y XHR).
//
// Mantenimiento: YouTube cambia su esquema seguido. Si vuelven los ads,
// suele bastar con añadir claves a AD_KEYS o afinar la regex de URL.
(function () {
  "use strict";
  if (!/(^|\.)(youtube\.com|youtube-nocookie\.com|youtubekids\.com)$/.test(location.hostname)) {
    return;
  }

  var AD_KEYS = [
    "adPlacements",
    "playerAds",
    "adSlots",
    "adBreakHeartbeatParams",
    "adParams",
  ];

  function prune(obj) {
    if (!obj || typeof obj !== "object") return obj;
    try {
      for (var i = 0; i < AD_KEYS.length; i++) {
        if (AD_KEYS[i] in obj) delete obj[AD_KEYS[i]];
      }
      var pr = obj.playerResponse;
      if (pr && typeof pr === "object") {
        for (var j = 0; j < AD_KEYS.length; j++) {
          if (AD_KEYS[j] in pr) delete pr[AD_KEYS[j]];
        }
      }
    } catch (e) {}
    return obj;
  }

  // 1) JSON.parse — cubre el ytInitialPlayerResponse embebido en el HTML.
  var origParse = JSON.parse;
  JSON.parse = function (text, reviver) {
    return prune(origParse.call(this, text, reviver));
  };

  // 2) Response.prototype.json — respuestas fetch consumidas como .json().
  try {
    var origJson = Response.prototype.json;
    Response.prototype.json = function () {
      return origJson.call(this).then(prune);
    };
  } catch (e) {}

  // 3) fetch — reescribe el cuerpo de /player y /next (los que traen los ads
  //    de vídeo) pruneando el JSON antes de devolverlo al player.
  var origFetch = window.fetch;
  if (typeof origFetch === "function") {
    window.fetch = function (input, init) {
      var url = "";
      try {
        url = typeof input === "string" ? input : (input && input.url) || "";
      } catch (e) {}
      var p = origFetch.apply(this, arguments);
      if (!/\/youtubei\/v1\/(player|next|reel_watch_sequence)/.test(url)) {
        return p;
      }
      return p.then(function (resp) {
        return resp
          .clone()
          .text()
          .then(function (body) {
            var out = body;
            try {
              out = JSON.stringify(prune(JSON.parse(body)));
            } catch (e) {}
            var r = new Response(out, {
              status: resp.status,
              statusText: resp.statusText,
              headers: resp.headers,
            });
            try {
              Object.defineProperty(r, "url", { value: resp.url });
            } catch (e) {}
            return r;
          })
          .catch(function () {
            return resp;
          });
      });
    };
  }

  // 4) XMLHttpRequest — algunas rutas de YouTube aún usan XHR para /player.
  try {
    var origOpen = XMLHttpRequest.prototype.open;
    XMLHttpRequest.prototype.open = function (method, url) {
      this.__ascuaYtAd =
        typeof url === "string" &&
        /\/youtubei\/v1\/(player|next|reel_watch_sequence)/.test(url);
      return origOpen.apply(this, arguments);
    };
    var origSend = XMLHttpRequest.prototype.send;
    XMLHttpRequest.prototype.send = function () {
      if (this.__ascuaYtAd) {
        var xhr = this;
        this.addEventListener("readystatechange", function () {
          if (xhr.readyState === 4 && xhr.responseType === "" && xhr.responseText) {
            try {
              var pruned = JSON.stringify(prune(JSON.parse(xhr.responseText)));
              Object.defineProperty(xhr, "responseText", { value: pruned });
              Object.defineProperty(xhr, "response", { value: pruned });
            } catch (e) {}
          }
        });
      }
      return origSend.apply(this, arguments);
    };
  } catch (e) {}

  // 5) ytInitialPlayerResponse global — se prunea al asignarlo YouTube.
  try {
    var stored;
    Object.defineProperty(window, "ytInitialPlayerResponse", {
      configurable: true,
      get: function () {
        return stored;
      },
      set: function (v) {
        stored = prune(v);
      },
    });
  } catch (e) {}
})();
