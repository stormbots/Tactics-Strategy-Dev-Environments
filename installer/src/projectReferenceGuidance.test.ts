import { describe, expect, it } from "../testing/unitApi";
import { validationGuidance } from "./validationGuidance";
import type { Check } from "./model";
const fail = (message: string): Check => ({ status: "FAIL", message });

describe("saved project location guidance", () => {
  it.each([
    "SDE could not check your workspace folder. Check the drive and folder access. Your saved choice has not been changed.",
    "Your workspace choice changed during the check. Check again to get current results.",
    "SDE could not check the project folder for Robotics. Review its saved location and Git access. Your files have not been changed.",
    "SDE could not read the configured project list. Create a support report.",
  ])("keeps saved-location uncertainty out of package repair: %s", (message) => {
    const result = validationGuidance(fail(message));
    expect(result?.category).toBe("Diagnostic review");
    expect(result?.operation).toBeUndefined();
    expect(result?.next).toContain("Check again");
    expect(result?.impact).toBeTruthy();
  });
});
