import { useNavigate } from "react-router-dom";
import { useAppStore } from "@/store";
import vi from "@/i18n/vi";

function Consent() {
  const navigate = useNavigate();
  const session = useAppStore((s) => s.session);

  const handleAccept = () => {
    // Consent accepted — navigate to preflight
    navigate("/preflight");
  };

  const handleDecline = () => {
    navigate("/");
  };

  return (
    <div className="flex-1 flex items-center justify-center p-8">
      <div className="w-full max-w-lg space-y-6">
        <h1 className="text-2xl font-bold text-center">{vi.consent.title}</h1>

        {session && (
          <div className="p-4 bg-blue-50 dark:bg-blue-900/20 rounded-lg">
            <p className="font-medium">{vi.consent.examInfo}: {session.examTitle}</p>
            <p className="text-sm text-gray-600 dark:text-gray-400">{session.studentName}</p>
          </div>
        )}

        <div className="space-y-3">
          <p className="font-medium">{vi.consent.whatWeCollect}:</p>
          <ul className="list-disc list-inside space-y-1 text-sm text-gray-700 dark:text-gray-300">
            {vi.consent.items.map((item, i) => (
              <li key={i}>{item}</li>
            ))}
          </ul>
        </div>

        <p className="text-sm text-amber-600 dark:text-amber-400 bg-amber-50 dark:bg-amber-900/20 p-3 rounded">
          {vi.consent.limitations}
        </p>

        <div className="flex gap-3">
          <button
            onClick={handleDecline}
            className="flex-1 py-2 px-4 border border-gray-300 dark:border-gray-600 rounded-lg hover:bg-gray-50 dark:hover:bg-gray-800"
          >
            Quay lại
          </button>
          <button
            onClick={handleAccept}
            className="flex-1 py-2 px-4 bg-blue-600 text-white rounded-lg hover:bg-blue-700 font-medium"
          >
            {vi.consent.agree} — {vi.consent.continue}
          </button>
        </div>
      </div>
    </div>
  );
}

export default Consent;
