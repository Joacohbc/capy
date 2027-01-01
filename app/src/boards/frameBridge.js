// Runs at the start of every board that is shown in a browser, before the code of its agent. Not a
// module of capy: it is read as text. The frame has no origin and the policy no network; WebRTC
// obeys no policy, so it goes away.
{
  const tell = parent.postMessage.bind(parent);
  for (const name of ["RTCPeerConnection", "webkitRTCPeerConnection", "RTCIceGatherer", "WebTransport"]) delete window[name];
  document.addEventListener("capy", ({ detail }) => typeof detail === "string" && tell(detail, "*"));
}
