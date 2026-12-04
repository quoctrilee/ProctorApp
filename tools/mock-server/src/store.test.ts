import { describe, expect, it } from "vitest";
import { SessionStore } from "./store.js";

describe("SessionStore", () => {
  it("creates a fresh session for the same room and machine after finish", () => {
    const store = new SessionStore();
    const params = {
      code: "DEMO-1234",
      student_name: "Test Student",
      student_id: "student-1",
      machine_id: "machine-1",
      dev_mode: true,
      base_url: "http://127.0.0.1:8787",
    };

    const first = store.join(params);
    store.finish(first.session_id, "app_closed");
    const second = store.join(params);

    expect(second.session_id).not.toBe(first.session_id);
    expect(second.state).toBe("active");
  });

  it("uses the SmartFarm Google Form URL for the survey seed", () => {
    const session = new SessionStore().join({
      code: "SURVEY-0001",
      student_name: "Test Student",
      student_id: "survey-test",
      machine_id: "survey-machine",
      dev_mode: true,
      base_url: "http://127.0.0.1:8787",
    });

    expect(session.exam.url).toBe(
      "https://docs.google.com/forms/d/e/1FAIpQLSeedfQ_dl8qX8Edlyoh_UizVb6vIy9jCpAJzMInuUV4mPxaEg/viewform",
    );
    expect(session.policy).toMatchObject({
      navigation: {
        allowed_origins: expect.arrayContaining(["https://docs.google.com"]),
      },
    });
  });
});
