import { afterEach, describe, expect, it } from "../testing/unitApi";
import { cleanup, render, screen } from "@testing-library/react";
import { SetupScopeSummary } from "./SetupScopeSummary";
afterEach(cleanup);
describe("captured setup scope", () => {
  it("shows the native workspace and zero configured projects without suggesting a missing requirement", () => {
    render(<SetupScopeSummary workspace={"C:\\Development"} projectCount={0} />);
    expect(screen.getByText("C:\\Development")).toBeTruthy();
    expect(screen.getByText("Projects listed for setup: 0.")).toBeTruthy();
  });
  it("shows the frozen project count as scope information", () => {
    render(<SetupScopeSummary workspace="/home/student/Development" projectCount={2} />);
    expect(screen.getByText("Projects listed for setup: 2.")).toBeTruthy();
    expect(screen.queryByRole("button")).toBeNull();
  });
  it("does not invent configuration evidence for a missing or older review response", () => {
    const { rerender } = render(<SetupScopeSummary workspace="/home/student/Development" projectCount={null} />);
    expect(screen.queryByText(/Projects listed/)).toBeNull();
    rerender(<SetupScopeSummary workspace={null} projectCount={4} />);
    expect(screen.queryByText(/Projects listed/)).toBeNull();
    expect(screen.queryByText(/Project workspace/)).toBeNull();
  });
});
