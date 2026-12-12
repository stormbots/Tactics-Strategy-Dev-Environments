import { test, expect } from "../testing/browserApi";
import axe from "axe-core";
import { chooseTheme, closeAppearance } from "./appearance-helpers";
for (const theme of ["Light", "Dark"] as const) for (const width of [390, 1140]) {
  test(`${theme} saved location decisions and follow-up remain together at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 1000 });
    const report = { code: 0, success: true, validation_collected_at: Math.floor(Date.now() / 1000), lines: ["SKYVIEW_EVENT|validation|PASS|Git: 2.49", "SKYVIEW_EVENT|summary|0|Complete"], log_path: "Synthetic browser fixture", platform: { label: "Linux Mint 22.3", supported: true } };
    await page.route("**/src/bridge.ts*", async (route) => {
      if (new URL(route.request().url()).searchParams.has("locationBaseline")) { await route.continue(); return; }
      await route.fulfill({ contentType: "application/javascript", body: `export * from '/src/bridge.ts?locationBaseline'; export const native=true; export async function inspect(){return ${JSON.stringify(report)}}` });
    });
    // Simulate the native boundary, not filesystem persistence or owner UAT.
    await page.route("**/src/projectLocations.ts*", (route) => route.fulfill({ contentType: "application/javascript", body: `
      let current={revision:2,workspace:'/home/student/Old workspace',projects:[{projectId:'Course',path:'/home/student/Existing clone'}],configuredProjects:['Course'],source:'saved',fingerprint:'old'};
      const checks=[{id:'Course',path:'/home/student/Existing clone',state:'existing',workingFolder:true}];
      let draft;window.locationFixture=[];
      export async function inspectLocations(){return {outcome:'notRequested',fingerprint:current.fingerprint,current,checks,checkComplete:true};}
      export async function reviewLocations(value){draft=value;window.locationFixture.push(['review',value]);return {reviewId:'native-choice',workspace:value.workspace,projects:checks};}
      export async function saveLocations(id){if(id!=='native-choice')throw Error('wrong context');window.locationFixture.push(['save',id]);current={...current,...draft,revision:draft.revision+1,fingerprint:'new'};return {outcome:'committed',fingerprint:'new',current,checks,checkComplete:true};}
      export async function discardLocations(id){window.locationFixture.push(['discard',id]);}
      export async function openSavedWorkspace(){window.locationFixture.push(['open']);}
    ` }));
    await page.goto("/");
    await expect(page.getByRole("heading", { name: "Ready!", exact: true })).toBeVisible();
    await chooseTheme(page, theme); await closeAppearance(page);
    const card = page.locator(".project-locations");
    await card.getByRole("button", { name: "Review project locations" }).click();
    await card.getByLabel("Workspace folder", { exact: true }).fill("/home/student/Chosen workspace");
    await expect(card.getByRole("button", { name: "Save these locations" })).toHaveCount(0);
    await card.getByRole("button", { name: "Review these locations" }).click();
    await expect(card.getByRole("group", { name: "Location choice review" })).toBeVisible();
    await card.getByRole("button", { name: "Save these locations" }).click();
    await expect(card.getByText(/Your location choice is saved/)).toBeVisible();
    await expect(card.getByRole("button", { name: "Save these locations" })).toHaveCount(0);
    await card.getByRole("button", { name: "Open saved workspace" }).click();
    const actions = await page.evaluate(() => (window as unknown as { locationFixture: unknown[][] }).locationFixture);
    expect(actions.filter((a) => a[0] === "save")).toEqual([["save", "native-choice"]]);
    expect(actions.filter((a) => a[0] === "open")).toHaveLength(1);
    await page.addScriptTag({ content: axe.source });
    const violations = await page.evaluate(async () => (await (window as unknown as { axe: typeof axe }).axe.run(".project-locations")).violations.map((v) => v.id));
    expect(violations).toEqual([]);
    const overflow = await page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth);
    expect(overflow).toBe(false);
  });
}
