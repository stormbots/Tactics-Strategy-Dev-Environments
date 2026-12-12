import { afterEach, describe, expect, it } from "../testing/unitApi";
import { cleanup, render, screen } from "@testing-library/react";
import { SetupScopeSummary } from "./SetupScopeSummary";
afterEach(cleanup);
describe("saved locations in operation approval", () => {
  it("shows explicit project destinations outside the workspace and preserves existing-folder uncertainty", () => {
    render(<SetupScopeSummary workspace="/home/student/Chosen workspace" projectCount={2} projects={[
      { id: "Course", path: "/home/student/Existing clone 学生", state: "existing" },
      { id: "New", path: "/home/student/Chosen workspace/New", state: "absent" },
    ]} />);
    expect(screen.getByRole("group", { name: "Reviewed project locations" })).toBeTruthy();
    expect(screen.getByText("/home/student/Existing clone 学生")).toBeTruthy();
    expect(screen.getByText("/home/student/Chosen workspace/New")).toBeTruthy();
    expect(screen.getByText(/files will be kept; checks will confirm/)).toBeTruthy();
    expect(screen.getByText(/Setup will copy the reviewed project here/)).toBeTruthy();
    expect(screen.queryByText("/home/student/Development")).toBeNull();
    expect(screen.queryByRole("button")).toBeNull();
  });
  it("does not show stale project paths when no reviewed workspace is present", () => {
    render(<SetupScopeSummary workspace={null} projectCount={1} projects={[
      { id: "Course", path: "C:\\Previous\\Course", state: "existing" },
    ]} />);
    expect(screen.queryByText("C:\\Previous\\Course")).toBeNull();
    expect(screen.queryByText(/Review where each project/)).toBeNull();
  });
});
