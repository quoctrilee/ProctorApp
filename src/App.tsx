import { Routes, Route } from "react-router-dom";
import Join from "./routes/Join";
import Consent from "./routes/Consent";
import Preflight from "./routes/Preflight";
import Running from "./routes/Running";
import Summary from "./routes/Summary";
import Recovery from "./routes/Recovery";
import Hud from "./routes/Hud";

function App() {
  return (
    <Routes>
      <Route path="/" element={<Join />} />
      <Route path="/consent" element={<Consent />} />
      <Route path="/preflight" element={<Preflight />} />
      <Route path="/running" element={<Running />} />
      <Route path="/summary" element={<Summary />} />
      <Route path="/recovery" element={<Recovery />} />
      <Route path="/hud" element={<Hud />} />
    </Routes>
  );
}

export default App;
