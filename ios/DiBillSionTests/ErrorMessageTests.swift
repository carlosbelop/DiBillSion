import XCTest
@testable import DiBillSion

final class ErrorMessageTests: XCTestCase {
    func testNotFoundMeansTheInviteOnlyWhenJoining() {
        let notFound = CoreError.Server(code: "not_found", reason: "no such group")
        XCTAssertTrue(AppModel.describe(notFound, joining: true).contains("invite"))
        let syncing = AppModel.describe(notFound)
        XCTAssertFalse(syncing.contains("invite"))
        XCTAssertTrue(syncing.contains("server"))
    }

    func testUpdateRequiredAsksToUpdate() {
        let old = CoreError.Server(code: "update_required", reason: "too old")
        XCTAssertTrue(AppModel.isUpdateRequired(old))
        XCTAssertFalse(AppModel.isUpdateRequired(CoreError.Offline(reason: "")))
        XCTAssertTrue(AppModel.describe(old).contains("Update the app"))
    }
}
